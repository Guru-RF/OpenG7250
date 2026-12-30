// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! ADC1 reader for the metering inputs of [HIS] HIS 85 (PLAN 22, M2; B9; P-SEN-2: the sensors
//! are read, not used for limits while TX is disabled). What the words mean is in
//! `g7250_radio::telemetry`.
//!
//! No task of its own: the safety tick's limits step makes a new reading at every tick
//! ([`fresh`]) and publishes it every `pending::SENSOR_READ_MS`; the TLM_* registers and the
//! High Priority status packet's words take the published one as it stands ([`published`]),
//! with no conversion of their own (0152 (a) S5). So the words' age is bounded only while the
//! safety tick runs in every pass that builds a status packet: the tick runs from every check of
//! port 1027 once due (A3.10), in the same P2 pass as the status packet (P2::tick_limits, then
//! the status from read_1027 and the tick's sends). Every wait on the ADC is bounded; an ADC that
//! does not answer is logged once and the status words stay 0, so a missing clock can never stall
//! the network loop.
//!
//! Register facts (RM0468, ADC and RCC chapters; channel numbers from the STM32H725 pin data):
//! - inputs: PA1_C ADC1_INP1 (supply), PF11 INP2 (forward), PA6 INP3 (reflected), PC4 INP4
//!   (PA current), PB1 INP5 (PA temperature); PA1_C is an analogue-only pad;
//! - the GPIO pins are not written here: only the safe state writes pins of the RF ports
//!   (docs/tx-lock-audit.md; test `forbidden`). PF11, PA6, PC4 and PB1 are in analogue mode from
//!   reset (RM0468, GPIOx_MODER reset values) and in no row of the safe-state table, so nothing
//!   changes them; if an earlier stage did, only the reading is wrong, never a pin level;
//! - the analogue switch between PA1 and PA1_C (SYSCFG_PMCR) is left as it is;
//! - kernel clock: per_ck (RCC_D3CCIPR ADCSEL = PER), which must be HSI (RCC_D1CCIPR PERSEL =
//!   HSI, 64 MHz, the only oscillator in use, main.rs); prescaler /2 in asynchronous mode; boost
//!   for up to 50 MHz, which covers the clock with or without the extra /2 of asynchronous mode;
//! - 12-bit results (N = 4095, record `cal_info`), single conversions, software start.

use core::cell::Cell;
use cortex_m::interrupt::{Mutex, free};
use embassy_stm32::pac;
use embassy_stm32::pac::adc::vals::{Adcaldif, Adstp, Boost, Difsel, Pcsel, Res, SampleTime};
use embassy_stm32::pac::adccommon::vals::{Ckmode, Presc};
use g7250_board::println;
use g7250_radio::telemetry::{Raw, pending};

/// A value only the net task's thread touches: locked without masking interrupts
/// (embassy_sync's thread-mode mutex, which refuses a lock from an interrupt).
type ThreadMutex<T> = embassy_sync::blocking_mutex::Mutex<embassy_sync::blocking_mutex::raw::ThreadModeRawMutex, core::cell::RefCell<T>>;

/// Channels of ADC1 in the order of [`Raw`]'s fields: forward, reflected, PA current, PA
/// temperature, supply.
const CHANNELS: [u8; 5] = [2, 3, 4, 5, 1];
/// Sampling time for every channel: long, for the detector and divider sources of unknown
/// impedance (HIS-11); 5 conversions take well under 0.2 ms at the clock above.
const SAMPLE: SampleTime = SampleTime::CYCLES64_5;
/// Bounds on the waits: regulator start-up (10 us in RM0468), calibration, enable, conversion.
const REGULATOR_US: u64 = 50;
const CALIBRATION_US: u64 = 20_000;
const READY_US: u64 = 1_000;
const CONVERSION_US: u64 = 200;

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Off,
    Ready,
    Failed,
}

#[derive(Clone, Copy)]
struct Reader {
    state: State,
    last: Option<Raw>,
    at_ms: u64,
}

static READER: Mutex<Cell<Reader>> = Mutex::new(Cell::new(Reader { state: State::Off, last: None, at_ms: 0 }));

/// Wait until `done` holds, at most `us` microseconds, with one more test after the bound
/// (g7250_radio::telemetry::bounded_wait): a preemption past the bound is not a failure.
fn wait(us: u64, done: impl Fn() -> bool) -> bool {
    let t = crate::now();
    g7250_radio::telemetry::bounded_wait(|| crate::since(t).as_micros(), us, done)
}

/// Set ADC1 up once, after `embassy_stm32::init`. Never fails loudly: an ADC that does not come
/// up leaves the status words at 0 and says why on the console.
pub fn init() {
    let state = match start() {
        Ok(()) => {
            println!("app: sensors: ADC1 ready (12 bit; fwd, rev, PA current, PA temperature, supply; P-SEN-1 pending)");
            State::Ready
        }
        Err(why) => {
            println!("app: sensors: ADC1 not started ({}); status power and supply words stay 0", why);
            State::Failed
        }
    };
    free(|cs| {
        let c = READER.borrow(cs);
        let mut r = c.get();
        r.state = state;
        c.set(r);
    });
}

fn start() -> Result<(), &'static str> {
    if pac::RCC.d1ccipr().read().persel() != pac::rcc::vals::Persel::HSI {
        return Err("per_ck is not HSI");
    }
    pac::RCC.d3ccipr().modify(|w| w.set_adcsel(pac::rcc::vals::Adcsel::PER));
    pac::RCC.ahb1enr().modify(|w| w.set_adc12en(true));
    let _ = pac::RCC.ahb1enr().read();

    pac::ADC12_COMMON.ccr().modify(|w| {
        w.set_ckmode(Ckmode::ASYNCHRONOUS);
        w.set_presc(Presc::DIV2);
    });
    let adc = pac::ADC1;
    if adc.cr().read().aden() {
        return Err("ADC1 already enabled by an earlier stage");
    }
    adc.cr().modify(|w| {
        w.set_deeppwd(false);
        w.set_advregen(true);
        w.set_boost(Boost::LT50);
    });
    let t = crate::now();
    while crate::since(t).as_micros() < REGULATOR_US {}

    adc.difsel().write(|w| {
        for n in 0..20 {
            w.set_difsel(n, Difsel::SINGLE_ENDED);
        }
    });
    adc.cr().modify(|w| {
        w.set_adcaldif(Adcaldif::SINGLE_ENDED);
        w.set_adcallin(true);
        w.set_adcal(true);
    });
    if !wait(CALIBRATION_US, || !adc.cr().read().adcal()) {
        return Err("calibration did not end");
    }

    adc.isr().write(|w| w.set_adrdy(true));
    adc.cr().modify(|w| w.set_aden(true));
    if !wait(READY_US, || adc.isr().read().adrdy()) {
        return Err("ADRDY not set");
    }

    adc.cfgr().modify(|w| {
        w.set_res(Res::BITS12V);
        w.set_cont(false);
    });
    adc.cfgr2().modify(|w| w.set_lshift(0));
    adc.pcsel().modify(|w| {
        for c in CHANNELS {
            w.set_pcsel(c as usize, Pcsel::PRESELECTED);
        }
    });
    adc.smpr(0).modify(|w| {
        for c in CHANNELS {
            w.set_smp(c as usize, SAMPLE);
        }
    });
    adc.sqr1().modify(|w| w.set_l(0));
    Ok(())
}

/// One conversion of channel `c`, tried up to g7250_radio::telemetry::CONVERSION_TRIES times,
/// or `None` if none ends in time (gate's B: a transient does not latch ADC1 failed).
fn convert(c: u8) -> Option<u16> {
    g7250_radio::telemetry::first_of(g7250_radio::telemetry::CONVERSION_TRIES, || convert_once(c))
}

/// One try: started, waited for at most CONVERSION_US; one that does not end is stopped (ADSTP;
/// RM0468, ADC_CR: ADSTART and ADSTP clear when the stop is done), so the next try starts afresh.
fn convert_once(c: u8) -> Option<u16> {
    let adc = pac::ADC1;
    adc.sqr1().modify(|w| w.set_sq(0, c));
    adc.isr().write(|w| {
        w.set_eoc(true);
        w.set_eos(true);
        w.set_ovr(true);
    });
    adc.cr().modify(|w| w.set_adstart(true));
    if !wait(CONVERSION_US, || adc.isr().read().eoc()) {
        adc.cr().modify(|w| w.set_adstp(Adstp::STOP));
        let _ = wait(CONVERSION_US, || !adc.cr().read().adstart());
        return None;
    }
    Some(adc.dr().read().rdata())
}

/// The published reading as it stands, with no conversion: the TLM_* registers (B9.4, fast
/// registers every 10 ms, from limits_step) and the status packet's words take it. The safety
/// tick's [`fresh`] publishes it every `SENSOR_READ_MS`, so it is never older than that and one
/// tick. The limits take [`fresh`]. In place of `latest`, which converted the five channels again
/// when the reading was 10 ms old (0152 (a) cut S5: in the status packet one call in ten, 11 to
/// 22 us, beside the tick's own conversion; in limits_step right after fresh had published, so
/// never). `None` while ADC1 is not ready, has failed, or has no reading yet.
pub fn published() -> Option<Raw> {
    let r = free(|cs| READER.borrow(cs).get());
    match r.state {
        State::Ready => r.last,
        State::Off | State::Failed => None,
    }
}

/// A new reading at every call, for the limits of Table A3-2 at the safety tick: the time from a
/// threshold to its action is then one tick gap and this conversion, not the published reading's
/// 10 ms on top (T-A3-81 (b) and (c), "within 10 ms of the injected sample"; radio
/// tests/stop_bound.rs). It is published too when the published reading is `SENSOR_READ_MS` old,
/// so the published cadence stays as it was. `None` while ADC1 is not ready or has failed.
pub fn fresh() -> Option<Raw> {
    let now = crate::now_ms();
    let r = free(|cs| READER.borrow(cs).get());
    match r.state {
        State::Ready => {}
        State::Off | State::Failed => return None,
    }
    let raw = convert_all()?;
    if r.last.is_none() || now.saturating_sub(r.at_ms) >= pending::SENSOR_READ_MS {
        publish(raw, now);
    }
    Some(raw)
}

/// The five channels converted now; a conversion that does not end marks the ADC failed.
fn convert_all() -> Option<Raw> {
    let mut w = [0u16; 5];
    for (i, c) in CHANNELS.into_iter().enumerate() {
        match convert(c) {
            Some(v) => w[i] = v,
            None => {
                println!("app: sensors: ADC1 conversion of channel {} did not end; reading stopped", c);
                free(|cs| {
                    let cell = READER.borrow(cs);
                    let mut s = cell.get();
                    s.state = State::Failed;
                    s.last = None;
                    cell.set(s);
                });
                return None;
            }
        }
    }
    Some(Raw { fwd: w[0], rev: w[1], pa_current: w[2], pa_temp: w[3], supply: w[4] })
}

/// `raw`, read at `now`, becomes the published reading.
fn publish(raw: Raw, now: u64) {
    free(|cs| {
        let cell = READER.borrow(cs);
        let mut s = cell.get();
        s.last = Some(raw);
        s.at_ms = now;
        cell.set(s);
    });
}

/// The sensor calibration in force: P-SEN-1 has no encoding yet (0095), so no law is
/// set and every engineering value is invalid.
// 0095 point 6: from the stored set's valid P-SEN-1 (P2::calibration_changed), set at start and
// after every calibration write; a set changes only between sessions (57 during one), so the
// laws are in force from the session whose record carries their constants.
// The laws follow the band of the DUC0 frequency in force with one constant set per band (fw
// review F2), so the stored P-SEN-1 is kept and each reading converted with its band's set.
// A thread-mode mutex, not a critical section (the set and the limits step both run in the net
// task): converting a reading under masked interrupts held the DRDY interrupt off past the next
// edge, 20 to 24 µs at every P2 tick (emu's trace on dc8b8d3c, PC in the PSen1 copies).
static CAL: ThreadMutex<Option<g7250_radio::calset::PSen1>> = ThreadMutex::new(core::cell::RefCell::new(None));

/// The longest gap between two limits steps while armed or keyed since the last load line
/// (g7250_radio::telemetry::LimitsGap; gate on the net-task sections). Net task only.
static LIMITS_GAP: ThreadMutex<g7250_radio::telemetry::LimitsGap> = ThreadMutex::new(core::cell::RefCell::new(g7250_radio::telemetry::LimitsGap::new()));

/// When the radio last became armed or keyed, on the backstop's clock (P2::note_live; gate 602
/// N2): the first live limits step's gap counts from it.
static LIVE_EDGE_US: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);

/// The radio became armed or keyed now (P2::note_live).
pub fn live_edge() {
    LIVE_EDGE_US.store(crate::backstop::now_us(), core::sync::atomic::Ordering::Relaxed);
}

/// The limits gap's maximum since the last call, us, and a new period (the load line's field).
pub fn take_limits_gap_max_us() -> u32 {
    LIMITS_GAP.lock(|g| g.borrow_mut().take())
}

/// The valid P-SEN-1 of the stored set (0095 point 6; calset::p_sen_1_of_set).
pub fn set_p_sen_1(p: Option<g7250_radio::calset::PSen1>) {
    CAL.lock(|c| *c.borrow_mut() = p);
    cal_changed();
}

/// The published reading's registers (item 2 E): the reading they were made from, the band, the
/// calibration's generation, and the registers. The published reading is new only every 10 ms,
/// and limits_input's registers depend only on it, the band and the P-SEN-1 and P-SEN-6 in
/// force, so between new readings the second limits_input of limits_step is not run again.
static PUB_REGS: ThreadMutex<Option<PubRegs>> = ThreadMutex::new(core::cell::RefCell::new(None));
/// [`PUB_REGS`]'s entry: the published reading, the band, the calibration's generation, the registers.
type PubRegs = (Option<Raw>, Option<usize>, u32, g7250_radio::telemetry::Registers);
/// The laws in force (telemetry::sensor_cal_in_force) for the calibration's generation and the
/// band, while they do not follow the reading (telemetry::sensor_cal_follows_reading; item D).
static LAWS: ThreadMutex<Option<Laws>> = ThreadMutex::new(core::cell::RefCell::new(None));
/// [`LAWS`]'s entry: the calibration's generation, the band, the laws.
type Laws = (u32, Option<usize>, g7250_radio::telemetry::SensorCal);
/// Bumped at every write of CAL or P6, so a cached register set is never from another calibration.
static CAL_GEN: ThreadMutex<u32> = ThreadMutex::new(core::cell::RefCell::new(0));

fn cal_changed() {
    CAL_GEN.lock(|g| {
        let mut g = g.borrow_mut();
        *g = g.wrapping_add(1);
    });
}

/// The PA temperature and current laws: the stored set's held P-SEN-6 (0094 point 6, 0102, Table
/// P-4; 0120), set at start and after every calibration write as P-SEN-1 is; none: those
/// registers invalid.
static P6: ThreadMutex<Option<g7250_radio::telemetry::PSen6>> = ThreadMutex::new(core::cell::RefCell::new(None));

/// The held P-SEN-6 of the stored set (calset::p_sen_6_of_set).
pub fn set_p_sen_6(p: Option<g7250_radio::telemetry::PSen6>) {
    P6.lock(|c| *c.borrow_mut() = p);
    cal_changed();
}

/// The sliding 100 ms forward-power window with the PEP estimate's crest factor (A3.4c;
/// g7250_radio::fwd_window, host-tested): the DUC's samples (p2.rs's DUC pass), the keyer's or the
/// tune carrier's constant envelope, and the coupler's readings (here). In DTCM, out of the AXI
/// RAM of the stack: all-zero is its empty state, and main zeroes the section at start
/// (rx::clear_dtcm). A thread-mode lock, not a critical section: every user is in the net task
/// (the DUC pass, limits_step, the key's start), and the window's walk over its 100 bins must not
/// hold off the DRDY interrupt (fw-m2's C1-b on 7b9b77bd; B11.7).
#[unsafe(link_section = ".dtcm")]
static FWD_WIN: embassy_sync::blocking_mutex::Mutex<embassy_sync::blocking_mutex::raw::ThreadModeRawMutex, core::cell::RefCell<g7250_radio::fwd_window::FwdWindows>> =
    embassy_sync::blocking_mutex::Mutex::new(core::cell::RefCell::new(g7250_radio::fwd_window::FwdWindows::new()));

/// `f` on the forward-power window (the net task only).
pub fn fwd_window<R>(f: impl FnOnce(&mut g7250_radio::fwd_window::FwdWindows) -> R) -> R {
    FWD_WIN.lock(|w| f(&mut w.borrow_mut()))
}

/// One step of the sensors: the latest ADC1 reading through the P-SEN-1 laws ([`CAL`]) into the
/// telemetry registers (`TLM_*`, `SENSOR_VALID`) and into the limits of Table A3-2 through the
/// key path (keypath.rs `on_sample`). With the laws and thresholds pending, every value is
/// `None` and no limit acts. A fault the limits ask for is entered in the board's latch (the arm
/// then drops with reason 6, A3.5). Returns whether `TX_STATE` or `LIMIT_STATUS` changed, and
/// the registers.
/// `iq_silent`: with DUC I&Q, the DUC has taken only zero samples in the last millisecond
/// (DucFifo::silent_since), so RF is not commanded and "RF while not keyed" runs in that gap
/// once it is longer than `t_blank` (A3.9a item 6; P-SEN-3).
// Out of line on purpose (gate 588 N1): its symbol is the entry every limits step passes, the
// one emu's probe times for the limits gap (the stamp's own point).
#[inline(never)]
pub fn limits_step(key: &mut g7250_safety::keypath::KeyPath, tx: &mut g7250_safety::tx::TxCore, now: u64, iq_silent: bool, rf: &mut impl g7250_safety::keypath::Keyer) -> (bool, g7250_radio::telemetry::Registers) {
    // The step's time for the limits-gap measure, first, on the backstop's clock (armed or keyed).
    let live = tx.state() != g7250_safety::tx::ArmState::Disarmed || key.keyed_or_keying();
    LIMITS_GAP.lock(|g| g.borrow_mut().step(crate::backstop::now_us(), live, LIVE_EDGE_US.load(core::sync::atomic::Ordering::Relaxed)));
    // The limits take a new reading at every safety tick (fresh); the registers keep the published
    // one at its 10 ms cadence (latest, B9.4), as before.
    let raw = fresh();
    let published = published();
    let band = key.tx_band();
    let generation = CAL_GEN.lock(|g| *g.borrow());
    let cached = PUB_REGS.lock(|r| r.borrow().filter(|&(p, b, g, _)| p == published && b == band && g == generation).map(|(.., regs)| regs));
    // The sample and registers of these readings (host-tested in g7250_radio::telemetry), with
    // interrupts on: the DRDY interrupt must never wait for this conversion. The registers from
    // the published reading: the new one's when they are the same reading, else the cached ones
    // when the published reading, the band and the calibration are unchanged (item 2 E).
    // The laws in force are kept, by reference, while the calibration and the band are unchanged
    // and they do not follow the reading (item D: each PSen1::sensor_cal built and copied a
    // 264-byte SensorCal twice, about 21 us at every tick on the emulator).
    let (mut s, regs) = CAL.lock(|c| {
        P6.lock(|p6| {
            let (c, p6) = (c.borrow(), p6.borrow());
            LAWS.lock(|l| {
                use g7250_radio::telemetry::{limits_input_cal, sensor_cal_follows_reading, sensor_cal_in_force};
                let mut l = l.borrow_mut();
                let follows = sensor_cal_follows_reading(c.as_ref(), band);
                let own;
                let laws = if follows {
                    own = sensor_cal_in_force(c.as_ref(), p6.as_ref(), band, raw.as_ref());
                    &own
                } else {
                    if !l.as_ref().is_some_and(|(g, b, _)| *g == generation && *b == band) {
                        *l = Some((generation, band, sensor_cal_in_force(c.as_ref(), p6.as_ref(), band, None)));
                    }
                    &l.as_ref().expect("set just above").2
                };
                // The registers of the new reading only when it is the published one (the SWR
                // register's square root is not taken for a reading that is not published; 0152
                // (a)); else the sample alone.
                let own = published == raw;
                let (s, regs) = limits_input_cal(raw.as_ref(), laws, now, own);
                let regs = match cached {
                    _ if own => regs,
                    Some(r) => r,
                    None => {
                        let pub_own;
                        let pub_laws = if follows {
                            pub_own = sensor_cal_in_force(c.as_ref(), p6.as_ref(), band, published.as_ref());
                            &pub_own
                        } else {
                            laws
                        };
                        limits_input_cal(published.as_ref(), pub_laws, now, true).1
                    }
                };
                (s, regs)
            })
        })
    });
    PUB_REGS.lock(|r| *r.borrow_mut() = Some((published, band, generation, regs)));
    // The coupler's reading into the 100 ms window, and the window into the sample (A3.4c); the
    // forward-power row acts on it only while keyed and once its thresholds are set.
    // The window only while keyed (the row judges only keyed samples): no walk over its bins in RX.
    let keyed = key.keyed().is_some();
    s.fwd_window = fwd_window(|w| {
        // The keyed edge first, so this step's window already starts at the key (fw-m2's K1).
        w.track_key(keyed, now);
        if let Some(mw) = s.fwd_mw {
            w.fwd(now, mw);
        }
        if keyed { w.window(now) } else { None }
    });
    let r = key.on_sample(s, iq_silent, tx, rf);
    match r.fault {
        Some(g7250_safety::fault::code::INTERNAL_ERROR) => {
            crate::fault::raise_internal(g7250_safety::fault::internal::LIMITS);
        }
        Some(code) => {
            crate::fault::raise(code);
        }
        None => {}
    }
    (r.changed, regs)
}

/// The `GET_SENSORS_RAW` reply (0098): the words of the latest reading, the same the
/// status packet and the limits use, with the time they were read; the sensors HIS 85 has
/// (forward, reflected, PA temperature 0, supply voltage, PA current). No reading yet: no entry.
/// It reads the cached words and starts no conversion, so the reply changes nothing.
pub fn sensors_raw_reply(now: u64, out: &mut [u8]) -> usize {
    let r = free(|cs| READER.borrow(cs).get());
    g7250_radio::telemetry::sensors_raw(r.last.as_ref(), r.at_ms, now, out)
}
