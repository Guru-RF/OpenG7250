//! UDP shell of the reference model: binds the level-1 ports of Table B2-1 on one address,
//! feeds the core, ticks it every millisecond, and serves the fixture control socket
//! (testbench/docs/testlist-format.md section 4) on TCP.
//!
//!   g7250-refmodel [--ip 127.0.0.1] [--netmask 255.0.0.0] [--mac 02:00:00:00:72:50]
//!                  [--tx locked|unlocked] [--cal none|rx|full] [--port-base 20000]
//!                  [--control 127.0.0.1:<base+7290>] [--endpoint-file PATH] [--f1 closed|open]
//!
//! Port base: the model binds each spec port p (Table B2-1) at local port base + p and writes
//! the mapping into the endpoint file as `radio.connect` (testlist-format v1.3 section 3). The
//! default base 20000 keeps the model off the spec ports 1024-7251, which the emulator runner
//! uses (its hosts[0] binds the fixed source ports 1024 and 7250), off 30000-38299, and below the
//! ephemeral port range (49152 and up on macOS), where client sockets take ports. The model
//! and the emulator runner must never share local ports. `--port-base 0` binds the spec ports
//! themselves; use it only when no emulator run can be going on this machine.

use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, TcpListener, UdpSocket};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use g7250_refmodel::codes::port;
use g7250_refmodel::json::{self, J};
use g7250_refmodel::radio::{App, Config, Radio, Rx, MS};

fn parse_mac(s: &str) -> [u8; 6] {
    let mut m = [0u8; 6];
    for (i, p) in s.split(':').enumerate().take(6) {
        m[i] = u8::from_str_radix(p, 16).expect("mac");
    }
    m
}

struct Ctl {
    line: String,
    reply: mpsc::Sender<String>,
}

fn main() {
    let mut cfg = Config::default();
    let mut control: Option<String> = None;
    let mut base: u16 = 20_000;
    let mut endpoint_file: Option<String> = None;
    let args: Vec<String> = std::env::args().collect();
    let mut i = 1;
    while i < args.len() {
        let v = args.get(i + 1).cloned().unwrap_or_default();
        match args[i].as_str() {
            "--ip" => cfg.ip = v.parse().expect("ip"),
            "--netmask" => cfg.netmask = v.parse().expect("netmask"),
            "--mac" => cfg.mac = parse_mac(&v),
            // locked: no calibration set (r1.0 before measurement); unlocked: a complete simulated
            // calibration set at start (Annex P "Tests")
            "--tx" => cfg.calibrated = v == "unlocked",
            // 0094 (b): whether the build holds the board values S2 and T3 (P-PWR-2); only with --proposed 0094
            "--build-pwr2" => cfg.build_pwr2 = match v.as_str() { "on" => true, "off" => false, o => panic!("--build-pwr2 on|off, not {o}") },
            "--build-patu1" => cfg.build_patu1 = match v.as_str() { "on" => true, "off" => false, o => panic!("--build-patu1 on|off, not {o}") },
            // the build's P-RF-3 (0119): mode0:<P_rf_off mW>, mode1 (the default) or off (a build without it)
            "--build-prf3" => cfg.build_prf3 = parse_prf3(&v).unwrap_or_else(|| panic!("--build-prf3 mode0:<mW>|mode1|off, not {v}")),
            // calibration set at start: none (DDC0 not offered, TX frozen), rx (P-RX-2 only: DDC0
            // offered, TX frozen; the default), full (complete simulated set, as --tx unlocked)
            "--cal" => match v.as_str() {
                "none" => { cfg.calibrated = false; cfg.rx_params = false; }
                "rx" => { cfg.calibrated = false; cfg.rx_params = true; }
                "full" => cfg.calibrated = true,
                o => panic!("--cal none|rx|full, not {o}"),
            },
            // the F1 gate of A1.8a item 3 (P-SYS-5): closed (default), or open with the streaming installer
            "--f1" => cfg.f1_open = match v.as_str() {
                "closed" => false,
                "open" => true,
                o => panic!("--f1 closed|open, not {o}"),
            },
            // decisions accepted 5 Dec 2026 (spec bc0335a): the model follows them; --proposed <id> is still accepted and
            // changes nothing, so older command lines run
            "--proposed" => match v.as_str() {
                "0084" | "0085" | "0086" | "0089" | "0090" | "0091a" | "0094" | "0095" | "0098" | "0099" | "0100"
                | "0101" | "0102" | "0103" | "0105" | "0106" | "0107a" | "0108" | "0110" => {}
                o => panic!("--proposed takes an accepted decision (0084 to 0110), not {o}"),
            },
            // 0105: a release build (SET_MEASUREMENT_FLAG answered 16) or a measurement build
            "--build" => cfg.measurement_build = match v.as_str() {
                "release" => false,
                "measurement" => true,
                o => panic!("--build release|measurement, not {o}"),
            },
            "--underrun" => cfg.underrun = match v.as_str() {
                "on" => true,
                "off" => false,
                o => panic!("--underrun on|off, not {o}"),
            },
            "--relays" => cfg.relays_settle = match v.as_str() {
                "settle" => true,
                "redirect" => false,
                o => panic!("--relays settle|redirect, not {o}"),
            },
            "--t-rf-off-ms" => cfg.t_rf_off_ms = v.parse().expect("--t-rf-off-ms N"),
            "--ddc0-keyed-max" => cfg.ddc0_keyed_max = v.parse().expect("--ddc0-keyed-max N (ksps, 0 or 48)"),
            "--sensor-noise" => cfg.sensor_noise = v.parse().expect("--sensor-noise N (raw counts)"),
            "--arm-confirm-delay-ms" => cfg.arm_confirm_delay_us = v.parse::<u64>().expect("--arm-confirm-delay-ms N") * 1000,
            "--control" => control = Some(v),
            "--port-base" => base = v.parse().expect("port base"),
            "--endpoint-file" => endpoint_file = Some(v),
            "-h" | "--help" => {
                println!("see the header of src/main.rs and README.md");
                return;
            }
            o => panic!("unknown option {o}"),
        }
        i += 2;
    }

    if base != 0 {
        // every local port the model or the bench uses: base+1024 .. base+9199
        let (lo, hi) = (base as u32 + 1024, base as u32 + 9_199);
        let overlaps = |a: u32, b: u32| lo <= b && a <= hi;
        if hi > 65_535 || overlaps(1024, 7251) || overlaps(30_000, 38_299) {
            panic!("port base {base}: local ports {lo}..{hi} must fit and avoid 1024-7251 and 30000-38299");
        }
    }
    let control = control.unwrap_or_else(|| format!("{}:{}", cfg.ip, base as u32 + 7290));
    let mut socks = Vec::new();
    for p in port::LEVEL1 {
        let lp = base + p;
        let s = UdpSocket::bind(SocketAddrV4::new(cfg.ip, lp)).unwrap_or_else(|e| panic!("bind {}:{lp}: {e}", cfg.ip));
        s.set_nonblocking(true).unwrap();
        s.set_broadcast(true).unwrap();
        socks.push((p, s));
    }
    let (tx, rxc) = mpsc::channel::<Ctl>();
    let listener = TcpListener::bind(&control).expect("control socket");
    std::thread::spawn(move || {
        for conn in listener.incoming().flatten() {
            let tx = tx.clone();
            std::thread::spawn(move || {
                let mut w = conn.try_clone().unwrap();
                for line in BufReader::new(conn).lines().map_while(Result::ok) {
                    let (rtx, rrx) = mpsc::channel();
                    if tx.send(Ctl { line, reply: rtx }).is_err() {
                        return;
                    }
                    let r = rrx.recv().unwrap_or_else(|_| "{\"ok\":false}".into());
                    if writeln!(w, "{r}").is_err() {
                        return;
                    }
                }
            });
        }
    });

    let mut fixtures = vec!["net.hosts", "power.cycle", "reset.wdt", "link.set", "hw.observe", "hw.trace", "hw.input", "state.dump", "key.log", "atu.sim", "net.inject", "time.wait", "time.advance", "trial.sim", "slot.corrupt", "log.corrupt", "flash.delay", "store.full", "reset.flags", "stop.sim", "vendor.install", "c3.lose", "cal.plant", "frame.fault", "build.prf3", "ch394.mac", "icmp.unreach", "sensor.set", "sensor.reader", "sen2.set", "pa.detector", "pa.observe", "rf.log", "duc.fifo", "seq.set", "token.set", "rx.signal", "net.log", "flash.log", "net.drop"];
    if cfg.f1_open {
        fixtures.push("installer.state");
    }
    let ep = J::obj(vec![
        ("format", J::Str("g7250-endpoint".into())),
        ("version", J::Num(1.0)),
        ("kind", J::Str("refmodel".into())),
        ("radio", J::obj(vec![
            ("ip", J::Str(cfg.ip.to_string())),
            ("netmask", J::Str(cfg.netmask.to_string())),
            ("mac", J::Str(cfg.mac.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(":"))),
            ("connect", if base == 0 { J::obj(vec![]) } else {
                // the open ports of Table B2-1, plus closed ports (nothing bound at base + p) so
                // that T-B3-21 can probe them (B11.9)
                J::Obj(port::LEVEL1.iter().chain([1028u16, 1030, 1036, 1100, 7249, 7252].iter())
                    .map(|p| (p.to_string(), J::Str(format!("{}:{}", cfg.ip, base + p)))).collect())
            }),
        ])),
        // with a port base, the bench binds its host sockets in base+9000 .. base+9199 (two hosts
        // on one address, different ports: different hosts, A2.2)
        ("hosts", if base == 0 {
            J::Arr(vec![J::obj(vec![("ip", J::Str(cfg.ip.to_string())), ("in_subnet", J::Bool(true))])])
        } else {
            let h = |lo: u32| J::obj(vec![("ip", J::Str(cfg.ip.to_string())), ("in_subnet", J::Bool(true)),
                                         ("bind", J::Str(cfg.ip.to_string())),
                                         ("ports", J::Arr(vec![J::Num(lo as f64), J::Num((lo + 99) as f64)]))]);
            J::Arr(vec![h(base as u32 + 9_000), h(base as u32 + 9_100)])
        }),
        ("broadcast", J::obj(vec![("limited", J::Bool(false)), ("directed", J::Null)])),
        ("control", J::obj(vec![("transport", J::Str("tcp".into())), ("address", J::Str(control.clone()))])),
        ("fixtures", J::Arr(fixtures.iter().map(|f| J::Str(f.to_string())).collect())),
        ("time_scale", J::Num(1.0)),
        ("model", J::obj(vec![("tx", J::Str(if cfg.calibrated { "unlocked" } else { "locked" }.into())),
                              ("f1_gate", J::Str(if cfg.f1_open { "open" } else { "closed" }.into())),
                              ("relays", J::Str(if cfg.relays_settle { "settle" } else { "redirect" }.into())),
                              ("t_rf_off_ms", J::Num((if cfg.t_rf_off_ms == 0 { 30 } else { cfg.t_rf_off_ms }) as f64)),
                              ("ddc0_keyed_max", J::Num(cfg.ddc0_keyed_max as f64)),
                              // the proposed decisions this model follows (--proposed), for the bench of branch
                              // tb/proposed: a test of a proposed row runs only where its switch is listed
                              // the simulated sensor conversion: engineering = raw x scale + offset (safety::SIM_CONV)
                              // the PA transfer the model simulates (P-PWR-1's stand-in): P = pa_full_mw x (drive / 255)^2
                              ("pa_full_mw", J::Num(g7250_refmodel::pa::P_FULL_MW)),
                              ("build_pwr2", J::Bool(cfg.build_pwr2)),
                              ("build_patu1", J::Bool(cfg.build_patu1)),
                              ("arm_confirm_delay_ms", J::Num((cfg.arm_confirm_delay_us / 1000) as f64)),
                              ("build_prf3", match cfg.build_prf3 { None => J::Str("off".into()),
                                  Some((0, p)) => J::Str(format!("mode0:{p}")), Some(_) => J::Str("mode1".into()) }),
                              ("sensor_conv", J::obj(g7250_refmodel::safety::SIM_CONV.iter().map(|(n, _, sc, off)|
                                  (*n, J::Arr(vec![J::Num(*sc as f64), J::Num(*off as f64)]))).collect())),
                              ("measurement_build", J::Bool(cfg.measurement_build))])),
    ]);
    if let Some(p) = &endpoint_file {
        std::fs::write(p, ep.dump() + "\n").expect("endpoint file");
    }
    eprintln!("g7250-refmodel on {} (tx {}), control {}", cfg.ip, if cfg.calibrated { "unlocked" } else { "locked" }, control);

    let t0 = Instant::now();
    // time.advance (model only) moves the model clock forward
    let offset = std::cell::Cell::new(0u64);
    let now = || t0.elapsed().as_micros() as u64 + offset.get();
    let mut radio = Radio::new(cfg, now());
    let mut buf = vec![0u8; 2048];
    let mut next_tick = now();
    let host_ip = radio.cfg.ip;
    let mut inject: Vec<(u64, SocketAddrV4, u16, Vec<u8>)> = Vec::new();
    let mut waits: Vec<(u64, mpsc::Sender<String>)> = Vec::new();
    loop {
        let mut busy = false;
        // Round robin, one datagram per socket per pass: closer to arrival order than draining
        // each socket in port order (the sockets give no order between ports).
        // Within a pass: a High Priority stop first, the set-up packets next, a High Priority run bit last
        // (radio::pass_rank).
        loop {
            let mut pass: Vec<(u16, SocketAddrV4, Vec<u8>)> = Vec::new();
            for (p, s) in &socks {
                if *p == g7250_refmodel::codes::port::HIGH_PRIORITY {
                    radio.on_1027_read(now()); // hp_gap_max_us: a pass that reads port 1027
                }
                if let Ok((n, from)) = s.recv_from(&mut buf) {
                    let SocketAddr::V4(src) = from else { continue };
                    pass.push((*p, src, buf[..n].to_vec()));
                }
            }
            if pass.is_empty() {
                break;
            }
            pass.sort_by_key(|(p, _, d)| g7250_refmodel::radio::pass_rank(*p, d));
            for (p, src, d) in &pass {
                let rx = Rx { src: *src, local_port: *p, to_ip: None, data: d };
                let t = now();
                if let Some(l) = radio.netlog.as_mut() {
                    l.add(t, true, *p, *src, d);
                }
                let out = radio.on_datagram(t, &rx);
                send_logged(&socks, out, &mut radio, now());
            }
            busy = true;
        }
        while let Ok(c) = rxc.try_recv() {
            // v1.7: net.inject and time.wait need the loop (the model's time is the wall clock)
            let req = json::parse(&c.line).ok();
            let op = req.as_ref().and_then(|r| r.get("op")).and_then(|o| o.as_str()).unwrap_or("").to_string();
            let args = req.as_ref().and_then(|r| r.get("args")).cloned().unwrap_or(J::Null);
            let okv = |v: J| J::obj(vec![("ok", J::Bool(true)), ("value", v)]).dump();
            if op == "net.inject" {
                let t0 = now();
                let port = args.get("to_port").and_then(|v| v.as_f64()).unwrap_or(0.0) as u16;
                let from = args.get("from_port").and_then(|v| v.as_f64()).unwrap_or(0.0) as u16;
                let src = SocketAddrV4::new(host_ip, from);
                let at: Vec<u64> = args.get("at_us").and_then(|v| v.as_arr()).map_or(vec![], |a| {
                    a.iter().map(|x| x.as_f64().unwrap_or(0.0) as u64).collect()
                });
                let pl: Vec<Vec<u8>> = args.get("payloads").and_then(|v| v.as_arr()).map_or(vec![], |a| {
                    a.iter().map(|x| unhex(x.as_str().unwrap_or(""))).collect()
                });
                let mut times = Vec::new();
                for (off, data) in at.iter().zip(pl) {
                    inject.push((t0 + off, src, port, data));
                    times.push(J::Num((t0 + off) as f64));
                }
                inject.sort_by_key(|x| x.0);
                let _ = c.reply.send(okv(J::obj(vec![("t_us", J::Arr(times))])));
            } else if op == "time.advance" {
                // {us} as the emulator has it; {s} accepted too
                let us = args.get("us").and_then(|v| v.as_f64())
                    .or_else(|| args.get("s").and_then(|v| v.as_f64()).map(|x| x * 1e6)).unwrap_or(0.0);
                offset.set(offset.get() + us as u64);
                let _ = c.reply.send(okv(J::obj(vec![("t_us", J::Num(now() as f64))])));
            } else if op == "time.wait" {
                let us = args.get("us").and_then(|v| v.as_f64()).unwrap_or(0.0) as u64;
                waits.push((now() + us, c.reply));
            } else {
                let reply = control_op(&mut radio, &c.line, now());
                let _ = c.reply.send(reply);
            }
        }
        // injected datagrams that are due, in their order (v1.7)
        while inject.first().map_or(false, |x| x.0 <= now()) {
            let (at, src, port, data) = inject.remove(0);
            let rx = Rx { src, local_port: port, to_ip: None, data: &data };
            // the arrival time is the placed time net.inject returned (t_us), not the loop's later pass: the
            // differences between injected packets are then exact (B11.6a's 10 ms rule, T-B11-13)
            if let Some(l) = radio.netlog.as_mut() {
                l.add(at, true, port, src, &data);
            }
            let out = radio.on_datagram(at, &rx);
            send_logged(&socks, out, &mut radio, now());
        }
        let tnow = now();
        waits.retain(|(at, tx)| {
            if *at <= tnow {
                let _ = tx.send(J::obj(vec![("ok", J::Bool(true)), ("value", J::obj(vec![("t_us", J::Num(tnow as f64))]))]).dump());
                false
            } else {
                true
            }
        });
        let t = now();
        if t >= next_tick {
            let out = radio.tick(t);
            send_logged(&socks, out, &mut radio, now());
            // every 1 ms on average: from the last due time, so the loop's own lateness does not stretch the 1 ms
            // timers (B9.4's keyed status period, T-B9-01); after a stall from now
            next_tick = if next_tick + MS > t { next_tick + MS } else { t + MS };
        }
        if !busy {
            std::thread::sleep(Duration::from_micros(200));
        }
    }
}

/// --build-prf3 and the fixture build.prf3: "mode0:<mW>" (P_rf_off above 0), "mode1" or "off".
fn parse_prf3(v: &str) -> Option<Option<(u8, u32)>> {
    match v {
        "off" => Some(None),
        "mode1" => Some(Some((1, 0))),
        _ => v.strip_prefix("mode0:").and_then(|p| p.parse::<u32>().ok()).filter(|p| *p > 0).map(|p| Some((0, p))),
    }
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2).filter_map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).ok()).collect()
}

/// Send, and log each datagram in net.log where it runs (from_radio, at the send).
fn send_logged(socks: &[(u16, UdpSocket)], mut out: Vec<g7250_refmodel::radio::Tx>, radio: &mut Radio, t: u64) {
    // net.drop (model): the next replies of a command from a radio port are not sent (a lost reply, T-A1-93)
    if let Some((port, cmd, left)) = radio.net_drop.as_mut() {
        out.retain(|x| {
            let hit = *left > 0 && x.src_port == *port && x.data.len() >= 14
                && u16::from_be_bytes([x.data[12], x.data[13]]) == *cmd;
            if hit {
                *left -= 1;
            }
            !hit
        });
    }
    if let Some(l) = radio.netlog.as_mut() {
        for x in &out {
            l.add(t, false, x.src_port, x.dst, &x.data);
        }
    }
    send(socks, out);
}

fn send(socks: &[(u16, UdpSocket)], out: Vec<g7250_refmodel::radio::Tx>) {
    use std::sync::atomic::{AtomicU64, Ordering};
    static FAILED: AtomicU64 = AtomicU64::new(0);
    for t in out {
        if let Some((_, s)) = socks.iter().find(|(p, _)| *p == t.src_port) {
            if let Err(e) = s.send_to(&t.data, t.dst) {
                // a send the host's stack refused (e.g. no buffer space in a burst): the packet is lost on the way
                // out, its number used; on stderr (the model log), the first 20
                let n = FAILED.fetch_add(1, Ordering::Relaxed);
                if n < 20 {
                    eprintln!("send failed from port {} ({} bytes): {e}", t.src_port, t.data.len());
                }
            }
        }
    }
}

fn control_op(r: &mut Radio, line: &str, now: u64) -> String {
    let ok = |v: J| J::obj(vec![("ok", J::Bool(true)), ("value", v)]).dump();
    let err = |e: &str| J::obj(vec![("ok", J::Bool(false)), ("error", J::Str(e.into()))]).dump();
    let Ok(req) = json::parse(line) else { return err("bad json") };
    let op = req.get("op").and_then(|o| o.as_str()).unwrap_or("");
    let args = req.get("args").cloned().unwrap_or(J::Null);
    r.now = now;
    match op {
        "hw.observe" => {
            // 0125: during RF_PATH_TEST's test state the T/R lines follow its T/R state and chain A holds its frame
            // with PA10 enabled; PB14 stays low and the bias DAC at 0
            let test = r.rf_test;
            let tx = r.hw.tx_levels || test.map_or(false, |(_, t, _)| t == 1);
            // the T/R lines follow the T/R relay as commanded (rf.log "tr"): TX from the key, through the CW hang
            // delay, back at RX only after RF gone (A3.9a item 4); not RF-on per element (openg7250, 6 Dec 2026)
            let tr = r.tr_lines_tx();
            // PA10 as its pin level (testlist-format hw.observe; HIS 85): high, 1, is chain A's outputs disabled, the
            // safe level of Table A3-6b; low, 0, only while RF_PATH_TEST's test state drives them (0125)
            let pa10 = test.is_none() as u8 as f64;
            let lvl = |b: bool| J::Num(b as u8 as f64);
            ok(J::obj(vec![
                ("t_us", J::Num(now as f64)),
                ("tr_lines", J::obj(vec![("PF4", lvl(!tr)), ("PF6", lvl(tr)), ("PC7", lvl(tr)), ("PH11", lvl(tr))])),
                ("spi1_a", J::obj(vec![("oe_PA10", J::Num(pa10)), ("last_frame", J::Num(match test {
                                           Some((f, _, _)) => f as f64, None => if tx { 0x80 as f64 } else { 0.0 } })),
                                       ("bit7_ever", J::Bool(r.hw.chain_a_bit7_ever || r.hw.tx_levels))])),
                ("spi1_b", J::obj(vec![("oe_PH10", J::Num(0.0)), ("last_frame", J::Null)])),
                // 0127: a 5-byte RF_PATH_TEST pulses each strobe once and leaves the values latched
                ("atu_latch_writes", J::obj(["PD13", "PG2", "PG5"].iter().zip(r.hw.atu_strobes)
                                              .map(|(k, n)| (*k, J::Num(n as f64))).collect())),
                ("atu_latch_values", J::obj(["PD13", "PG2", "PG5"].iter().zip(r.hw.atu_latches)
                                              .map(|(k, v)| (*k, J::Num(v as f64))).collect())),
                // the bias follows the key only: RF_PATH_TEST holds PB14 low (drive and bias at VrefL, 0125)
                ("pa_dac", J::obj(vec![("reset_PB14", J::Num(0.0)), ("bias_nonzero_ever", J::Bool(r.hw.bias_nonzero_ever || r.hw.tx_levels)),
                                       // v1.3 "ch": the last word per DAC channel 1-8 (index channel - 1); the model
                                       // gives the bias channels 2, 7, 8 (P-PWR-5 while keyed, 0 unkeyed), the rest null
                                       ("ch", {
                                           let b = r.bias_codes();
                                           let n = |v: u16| J::Num(v as f64);
                                           J::Arr(vec![J::Null, n(b[0]), J::Null, J::Null, J::Null, J::Null, n(b[1]), n(b[2])])
                                       })])),
                ("codec_reset_PB10", J::Num(0.0)),
                ("PD12", J::Num(0.0)),
                // v1.4: mode and level per watched pin; the model drives every HIS 85 item as the
                // HIS asks and leaves PD5 high-impedance (allowed by HIS 70)
                ("pins", {
                    let out = |l: J| J::obj(vec![("mode", J::Str("output".into())), ("level", l)]);
                    J::obj(vec![
                        ("PF4", out(lvl(!tx))), ("PF6", out(lvl(tx))), ("PC7", out(lvl(tx))), ("PH11", out(lvl(tx))),
                        ("PA10", out(J::Num(pa10))), ("PH10", out(J::Num(1.0))),
                        ("PD13", out(J::Num(1.0))), ("PG2", out(J::Num(1.0))), ("PG5", out(J::Num(1.0))),
                        ("PD12", out(J::Num(0.0))), ("PB10", out(J::Num(0.0))), ("PH9", out(J::Num(1.0))),
                        ("PD5", J::obj(vec![("mode", J::Str("analog".into())), ("level", J::Str("z".into()))])),
                    ])
                }),
                ("model_note", J::Str("notional state of the reference model, not pins".into())),
            ]))
        }
        "hw.trace" => {
            // start: the latched "ever" flags count from now (the model has no raw event list;
            // stop returns an empty list)
            let action = args.get("action").and_then(|v| v.as_str()).unwrap_or("start");
            if action == "start" {
                r.hw.chain_a_bit7_ever = r.hw.tx_levels;
                r.hw.bias_nonzero_ever = r.hw.tx_levels;
                return ok(J::Null);
            }
            // stop: v1.2 shape; the model has no raw events and writes no trace file
            ok(J::obj(vec![("count", J::Num(0.0)), ("dropped", J::Num(0.0))]))
        }
        "hw.input" => {
            // local PTT (PH6) and KEY contacts (PH3, PH4): not used in v1.0 (0030), so the model
            // records the level and nothing follows from it
            let pin = args.get("pin").and_then(|v| v.as_str()).unwrap_or("");
            if !["PH3", "PH4", "PH6"].contains(&pin) {
                return err(&format!("pin not offered: {pin}"));
            }
            let level = args.get("level").and_then(|v| v.as_f64()).unwrap_or(0.0) as u8;
            r.count(&format!("hw.input.{pin}.{level}"));
            ok(J::Null)
        }
        "power.cycle" => {
            if !r.not_this_firmware() {
                r.reset("power-on", None);
            }
            ok(J::Null)
        }
        "reset.wdt" => {
            if !r.not_this_firmware() {
                r.reset("watchdog", None);
            }
            ok(J::Null)
        }
        "installer.state" if r.cfg.f1_open => {
            // model only, --f1 open: what the application area holds (A1.8a item 3)
            let i = r.mgmt().inst.as_ref();
            let state = match r.app {
                App::Stock => "stock",
                App::Nothing => "nothing",
                App::Own if i.map_or(false, |i| i.erased()) => "writing",
                App::Own if i.is_some() => "before-erase",
                App::Own => "own",
            };
            ok(J::obj(vec![
                ("state", J::Str(state.into())),
                ("sectors", J::Num(i.map_or(0, |i| i.sectors) as f64)),
                ("bytes_written", J::Num(i.map_or(0, |i| i.flash.len()) as f64)),
                ("secret_stored", J::Bool(r.mgmt().secret.is_some())),
            ]))
        }
        "vendor.install" => {
            // model only: the vendor path through the controller puts this firmware back
            // (A1.8a item 9): a fresh radio without a secret, its first-secret window open
            r.vendor_install(now);
            ok(J::Null)
        }
        "sensor.set" => {
            // model only (testlist-format section 4): a sensor value in the units of its name; null: missing.
            // The values act only while TX is enabled, with the simulated limits of safety.rs (placeholders).
            let name = args.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let value = match args.get("value") {
                Some(J::Null) | None => None,
                Some(v) => match v.as_f64() {
                    Some(x) => Some(x),
                    None => return err("sensor.set: value must be a number or null"),
                },
            };
            let while_keyed = matches!(args.get("while_keyed"), Some(J::Bool(true)));
            match r.sensors.set_with(name, value, while_keyed) {
                // t_us: the model's clock when the value is in place; the next safety tick reads it (T-A3-02)
                Ok(()) => ok(J::obj(vec![("t_us", J::Num(now as f64))])),
                Err(e) => err(&e),
            }
        }
        "sensor.reader" => {
            // model only (T-A3-84): {failed: true} fails the sensor reader ADC1 ([HIS] HIS 85: forward, reflected, PA
            // temperature, supply, current), detected at once (spec 32b32083); {failed: false} it reads again. The
            // model's second reader (PA temperature sensors 1-3; a model construct, not the board's layout) does not
            // fail
            let failed = match args.get("failed") {
                Some(J::Bool(b)) => *b,
                _ => return err("sensor.reader: failed must be true or false"),
            };
            r.sensors.reader_failed = failed;
            ok(J::obj(vec![("t_us", J::Num(now as f64)), ("failed", J::Bool(failed))]))
        }
        "sen2.set" => {
            // model only (T-A3-84): the build's P-SEN-2 (a board value) in place of the simulated one, {entries: [[kind,
            // index, read_us, response_us, detect_ms, low, high], ...]} (Table P-4, 0137), or {entries: null} back to
            // the simulated value; an entry list that does not decode is refused
            match args.get("entries") {
                Some(J::Null) | None => {
                    r.cfg.sen2 = None;
                    ok(J::obj(vec![("entries", J::Null)]))
                }
                Some(J::Arr(es)) => {
                    let mut v = vec![es.len() as u8];
                    for e in es {
                        let n: Vec<f64> = match e {
                            J::Arr(xs) => xs.iter().filter_map(|x| x.as_f64()).collect(),
                            _ => Vec::new(),
                        };
                        if n.len() != 7 {
                            return err("sen2.set: each entry is [kind, index, read_us, response_us, detect_ms, low, high]");
                        }
                        v.extend_from_slice(&[n[0] as u8, n[1] as u8]);
                        for x in &n[2..5] {
                            v.extend_from_slice(&(*x as u32).to_be_bytes());
                        }
                        for x in &n[5..7] {
                            v.extend_from_slice(&(*x as u16).to_be_bytes());
                        }
                    }
                    if g7250_refmodel::encodings::sen2(&v).len() != es.len() {
                        return err("sen2.set: the entries do not decode as P-SEN-2 (Table P-4)");
                    }
                    r.cfg.sen2 = Some(v);
                    ok(J::obj(vec![("entries", J::Num(es.len() as f64))]))
                }
                _ => err("sen2.set: entries must be a list or null"),
            }
        }
        "rx.signal" => {
            // model only (T-B11-17): {kind: "counter"} makes each DDC0 sample carry I = n mod 2^24, Q = 2^24 - 1 - I,
            // n its index at the 384 ksps base rate counted from this call (step 384 / rate); {kind: "off"} the normal
            // content
            let kind = args.get("kind").and_then(|v| v.as_str()).unwrap_or("");
            match kind {
                "counter" => r.rx_counter = Some(0),
                "off" => r.rx_counter = None,
                _ => return err("rx.signal: kind must be counter or off"),
            }
            ok(J::obj(vec![("kind", J::Str(kind.into())), ("state", J::Str(if kind == "off" { "off" } else { "on" }.into()))]))
        }
        "seq.set" => {
            // model only (T-B6-07): the next packet the model sends from local port 1035 (DDC0), 1025 (status) or 7250
            // (registers) carries `value`; the counter goes on from there and rolls over after 0xFFFFFFFF (B2.7)
            let port = args.get("port").and_then(|v| v.as_f64()).unwrap_or(0.0) as u16;
            let value = args.get("value").and_then(|v| v.as_f64());
            match (port, value) {
                (1035 | 1025 | 7250, Some(v)) if (0.0..=4_294_967_295.0).contains(&v) => {
                    r.set_seq(port, v as u32);
                    ok(J::obj(vec![]))
                }
                _ => err("seq.set: port 1035, 1025 or 7250 and a value 0 to 0xFFFFFFFF"),
            }
        }
        "token.set" => {
            // model only (T-B8-17): {boot_counter?, n?, read?} sets the stored boot counter (the next start increments
            // it) and the per-boot counter (the next token is made from n + 1), B10.2 item 5; the reply gives the values
            // in force and the current TX_ARM_TOKEN; read (or no field) changes nothing
            let num = |k: &str| args.get(k).map(|v| v.as_f64().filter(|x| (0.0..=4_294_967_295.0).contains(x) && x.fract() == 0.0));
            let known = ["boot_counter", "n", "read"];
            let (b, n) = (num("boot_counter"), num("n"));
            let other = match &args { J::Obj(m) => m.iter().any(|(k, _)| !known.contains(&k.as_str())), _ => false };
            if other || b == Some(None) || n == Some(None) {
                err("token.set: boot_counter and n 0 to 0xFFFFFFFF, read true; no other field")
            } else {
                r.set_token_counters(b.flatten().map(|x| x as u32), n.flatten().map(|x| x as u32));
                ok(J::obj(vec![("boot_counter", J::Num(r.cfg.boot_counter as f64)), ("n", J::Num(r.token_n as f64)),
                               ("token", J::Num(r.token as f64))]))
            }
        }
        "duc.fifo" => {
            // model only: the DUC FIFO of B10.7 (duc.rs); {action: "reset"} restarts the counts and the maximum
            if args.get("action").and_then(|v| v.as_str()) == Some("reset") {
                r.duc_fifo.reset_counts();
            }
            let f = &r.duc_fifo;
            ok(J::obj(vec![
                ("t_us", J::Num(now as f64)), ("fill", J::Num(f.fill() as f64)),
                ("max_unkeyed", J::Num(f.max_unkeyed as f64)), ("accepted", J::Num(f.accepted as f64)),
                ("discarded", J::Num(f.discarded as f64)), ("dropped", J::Num(f.dropped as f64)),
                ("sent", J::Num(f.sent as f64)),
                ("first_age_us", f.first.map_or(J::Null, |(a, _)| J::Num(a as f64))),
                ("first_seq", f.first.map_or(J::Null, |(_, s)| J::Num(s as f64))),
            ]))
        }
        "rf.log" => {
            // model only: the RF-path events of A3.9a since start (relay, tr, send, rf, key), t_us, value; and the
            // safety core's actions (reduce 0/1, status = LIMIT_STATUS, fault = FAULT_CODE) for the reaction times
            let action = args.get("action").and_then(|v| v.as_str()).unwrap_or("read");
            if action == "start" {
                // the relay state in force as the first event: a state that does not change still shows (A3.6: at a
                // session end the receive relay state stays for the same host's restart)
                let st = r.rf.state as u32;
                r.rf.log = Some(vec![(now, "relay", st)]);
                return ok(J::obj(vec![("t_us", J::Num(now as f64))]));
            }
            let ev = r.rf.log.clone().unwrap_or_default();
            if action == "stop" {
                r.rf.log = None;
            }
            ok(J::obj(vec![("events", J::Arr(ev.iter().map(|(t, k, v)| J::obj(vec![
                ("t_us", J::Num(*t as f64)), ("kind", J::Str(k.to_string())), ("value", J::Num(*v as f64))])).collect()))]))
        }
        "pa.detector" => {
            // model only: the detector kind of Table A3-3 (pep_env, pep, mean); simulated, default mean
            let k = args.get("kind").and_then(|v| v.as_str()).unwrap_or("");
            match g7250_refmodel::pa::Detector::parse(k) {
                Some(d) => {
                    r.pa.detector = d;
                    ok(J::Null)
                }
                None => err(&format!("pa.detector: kind {k} (pep_env, pep, mean)")),
            }
        }
        "pa.observe" => {
            // model only: the 100 ms window of A3.4c as the coupler sees it (REDUCE applied)
            let o = r.pa.observe(now);
            ok(J::obj(vec![("mean_mw", J::Num(o.mean_mw)), ("pep_mw", J::Num(o.pep_mw)),
                           ("carrier_mw", J::Num(o.carrier_mw)), ("estimate_mw", J::Num(o.estimate_mw)),
                           ("cf", J::Num(o.cf)), ("reduce", J::Num(o.reduce)), ("cap_mw", J::Num(o.cap_mw)),
                           ("drive", J::Num(r.last_drive as f64)),
                           // 0086 point 4: REDUCE lowers the drive in force, not byte 345; the model's PA maps drive
                           // to power as drive^2, so the reduction factor on power is one of drive^2
                           ("drive_in_force", J::Num(r.last_drive as f64 * o.reduce.sqrt()))]))
        }
        "link.set" => {
            let sp = args.get("speed").and_then(|v| v.as_f64()).unwrap_or(100.0) as u16;
            r.link_mbit = sp;
            ok(J::Null)
        }
        "flash.log" => {
            // format v1.8 (model): the model's erases and programs, the emulator's shape (one bank, 128 KiB sectors)
            let action = args.get("action").and_then(|v| v.as_str()).unwrap_or("read");
            if action == "start" {
                r.flashlog = Some(Default::default());
                return ok(J::obj(vec![("t_us", J::Num(now as f64))]));
            }
            let Some(l) = r.flashlog.as_ref() else { return err("flash.log not started") };
            let from = args.get("from").and_then(|v| v.as_f64()).unwrap_or(0.0) as usize;
            const PAGE: usize = 5000;
            let entries: Vec<J> = l.entries.iter().skip(from).take(PAGE).map(|(t, kind, addr, len, boot)| {
                let sector = (addr.saturating_sub(0x0800_0000)) / (128 * 1024);
                J::obj(vec![("t_us", J::Num(*t as f64)), ("op", J::Str((*kind).into())), ("bank", J::Num(1.0)),
                            ("sector", J::Num(sector as f64)), ("address", J::Num(*addr as f64)),
                            ("len", J::Num(*len as f64)), ("result", J::Str("ok".into())), ("boot", J::Num(*boot as f64))])
            }).collect();
            let v = J::obj(vec![("t_us", J::Num(now as f64)), ("count", J::Num(l.entries.len() as f64)),
                                ("dropped", J::Num(l.dropped as f64)), ("from", J::Num(from as f64)),
                                ("next", J::Num((from + entries.len()) as f64)), ("entries", J::Arr(entries))]);
            if action == "stop" {
                r.flashlog = None;
            }
            ok(v)
        }
        "net.drop" => {
            // model only (T-A1-93): {radio_port, command (code), count}: the next `count` replies of that command from
            // that port are dropped; count 0 ends it
            let port = args.get("radio_port").and_then(|v| v.as_f64()).unwrap_or(7251.0) as u16;
            let cmd = args.get("command").and_then(|v| v.as_f64()).unwrap_or(0.0) as u16;
            let count = args.get("count").and_then(|v| v.as_f64()).unwrap_or(1.0) as u32;
            r.net_drop = if count == 0 { None } else { Some((port, cmd, count)) };
            ok(J::obj(vec![("radio_port", J::Num(port as f64)), ("command", J::Num(cmd as f64)), ("count", J::Num(count as f64))]))
        }
        "net.log" => {
            // format v1.6 (model): the datagrams both ways on the model's clock; start empties and records, read
            // {from} pages, stop reads and stops
            let action = args.get("action").and_then(|v| v.as_str()).unwrap_or("read");
            if action == "start" {
                r.netlog = Some(Default::default());
                return ok(J::obj(vec![("t_us", J::Num(now as f64))]));
            }
            let Some(l) = r.netlog.as_ref() else { return err("net.log not started") };
            let from = args.get("from").and_then(|v| v.as_f64()).unwrap_or(0.0) as usize;
            const PAGE: usize = 5000;
            let entries: Vec<J> = l.entries.iter().skip(from).take(PAGE).map(|(t, to, port, peer, len, head)| {
                J::obj(vec![("t_us", J::Num(*t as f64)),
                            ("dir", J::Str(if *to { "to_radio" } else { "from_radio" }.into())),
                            ("socket", J::Num(*port as f64)), ("radio_port", J::Num(*port as f64)),
                            ("peer", J::Str(peer.to_string())), ("len", J::Num(*len as f64)),
                            ("head", J::Str(head.iter().take(16).map(|b| format!("{b:02x}")).collect())),
                            ("data", if *port == g7250_refmodel::codes::port::MGMT {
                                J::Str(head.iter().map(|b| format!("{b:02x}")).collect())
                            } else {
                                J::Null
                            })])
            }).collect();
            let v = J::obj(vec![("t_us", J::Num(now as f64)), ("count", J::Num(l.entries.len() as f64)),
                                ("dropped", J::Num(l.dropped as f64)), ("from", J::Num(from as f64)),
                                ("next", J::Num((from + entries.len()) as f64)), ("entries", J::Arr(entries))]);
            if action == "stop" {
                r.netlog = None;
            }
            ok(v)
        }
        "key.log" => {
            // format v1.5: key changes and High Priority arrivals, paged, capped
            const CAP: usize = 100_000;
            let action = args.get("action").and_then(|v| v.as_str()).unwrap_or("read");
            if action == "start" {
                r.keylog = Some(Default::default());
                return ok(J::obj(vec![("t_us", J::Num(now as f64))]));
            }
            let Some(l) = r.keylog.as_ref() else { return err("key.log not started") };
            let from_k = args.get("from_key").and_then(|v| v.as_f64()).unwrap_or(0.0) as usize;
            let from_h = args.get("from_hp").and_then(|v| v.as_f64()).unwrap_or(0.0) as usize;
            const PAGE: usize = 2000;
            let key: Vec<J> = l.key.iter().skip(from_k).take(PAGE)
                .map(|(t, on)| {
                    // the model's other RF signals follow the key: T/R lines at TX levels and
                    // a non-zero bias while keyed (v1.5 "tr", "bias_nonzero")
                    let l = |b: bool| J::Num(b as u8 as f64);
                    J::obj(vec![("t_us", J::Num(*t as f64)), ("on", l(*on)),
                                ("tr", J::obj(vec![("PF4", l(!*on)), ("PF6", l(*on)), ("PC7", l(*on)), ("PH11", l(*on))])),
                                ("bias_nonzero", J::Bool(*on))])
                }).collect();
            let hp: Vec<J> = l.hp.iter().skip(from_h).take(PAGE)
                .map(|(t, seq, b4, b5)| J::obj(vec![("t_us", J::Num(*t as f64)), ("seq", J::Num(*seq as f64)),
                                                    ("b4", J::Num(*b4 as f64)), ("b5", J::Num(*b5 as f64))])).collect();
            let dropped = l.key.len().saturating_sub(CAP) + l.hp.len().saturating_sub(CAP);
            let v = J::obj(vec![
                ("t_us", J::Num(now as f64)),
                ("key", J::Arr(key)), ("hp", J::Arr(hp)),
                ("count_key", J::Num(l.key.len().min(CAP) as f64)), ("count_hp", J::Num(l.hp.len().min(CAP) as f64)),
                ("dropped", J::Num(dropped as f64)),
            ]);
            if action == "stop" {
                r.keylog = None;
            }
            ok(v)
        }
        "log.corrupt" => {
            // model only: the entry with this sequence number fails its check at the next start
            let n = args.get("seq").and_then(|v| v.as_f64()).unwrap_or(-1.0);
            if !r.log.iter().any(|e| e.0 as f64 == n) {
                return err("log.corrupt: no such entry");
            }
            r.log_corrupt = Some(n as u32);
            ok(J::Null)
        }
        "stop.sim" => {
            // model only: the firmware stops by itself (A3.6); `log` false: its line never reaches the log
            if !r.not_this_firmware() {
                let log = args.get("log").map_or(true, |v| *v != J::Bool(false));
                r.stop(if log { Some("restart: stop 1") } else { None });
            }
            ok(J::Null)
        }
        "icmp.unreach" => {
            // the CH394 reports an ICMP port unreachable for this destination (B11.10; T-B11-09): {"port": n, "ip"?:
            // "a.b.c.d"} (default ip: the owner's, else 127.0.0.1)
            let Some(port) = args.get("port").and_then(|v| v.as_f64()).map(|p| p as u16) else {
                return err("icmp.unreach: port missing");
            };
            let ip = match args.get("ip").and_then(|v| v.as_str()) {
                Some(s) => match s.parse::<Ipv4Addr>() { Ok(a) => a, Err(_) => return err("icmp.unreach: ip") },
                None => r.session.as_ref().map_or(Ipv4Addr::LOCALHOST, |s| *s.owner.ip()),
            };
            r.icmp_unreach(ip, port);
            ok(J::Null)
        }
        "ch394.mac" => {
            // model only (0117; T-B3-35): the CH394's own MAC address from the next start on: {"mac": "hex, 12 digits"}
            let m = args.get("mac").and_then(|v| v.as_str()).map(|v| unhex(&v.replace(':', ""))).unwrap_or_default();
            if m.len() != 6 {
                return err("ch394.mac: mac must be 6 bytes of hex");
            }
            r.ch394_mac.copy_from_slice(&m);
            ok(J::Null)
        }
        "cal.plant" => {
            // model only (0120; T-A1-107, T-A1-108): a stored calibration set as an earlier build wrote it, placed in
            // the store outside SET_CALIBRATION (its entries not checked now); the next start checks it (0120)
            let Some(set) = args.get("set").and_then(|v| v.as_str()) else { return err("cal.plant: set (hex) missing") };
            match g7250_refmodel::mgmt::parse_cal(&unhex(set), true) {
                Some(c) => {
                    r.cal = Some(c);
                    ok(J::Null)
                }
                None => err("cal.plant: not a SET_CALIBRATION payload (Table M-5)"),
            }
        }
        "build.prf3" => {
            // model only (0119; T-A1-107): this build's P-RF-3 as another build would hold it, from now on:
            // {"value": "mode0:<mW>" | "mode1" | "off"}
            let v = args.get("value").and_then(|v| v.as_str()).unwrap_or("");
            match parse_prf3(v) {
                Some(p) => {
                    r.cfg.build_prf3 = p;
                    ok(J::Null)
                }
                None => err("build.prf3: value mode0:<mW> (above 0), mode1 or off"),
            }
        }
        "c3.lose" => {
            // model only: the C-3 record cannot be read from the next start on, as after a double ECC
            // error in it (0072); C-3 is then lost until a SET_CONFIG of every C-3 item
            r.c3_unreadable = true;
            ok(J::Null)
        }
        "frame.fault" => {
            // model only (0146; T-A1-112): the next 0x01 configuration frame gets byte 0 bit 2 set after the check at
            // the write; {clear: true} drops it unfired
            r.frame_fault = !matches!(args.get("clear"), Some(J::Bool(true)));
            ok(J::Null)
        }
        "store.full" => {
            // model only: the next UPDATE_BLOCK or UPDATE_VERIFY finds no room in the store
            r.store_full = true;
            ok(J::Null)
        }
        "reset.flags" => {
            // model only: the reset flags of the next start, e.g. [] or ["software", "power-on"]
            let Some(J::Arr(a)) = args.get("flags") else { return err("reset.flags: flags missing") };
            r.next_flags = Some(a.iter().filter_map(|v| v.as_str()).map(|s| s.to_string()).collect());
            ok(J::Null)
        }
        "flash.delay" => {
            // model only: the flash work of the next `count` requests takes `us` (0069)
            let us = args.get("us").and_then(|v| v.as_f64()).unwrap_or(0.0) as u64;
            r.flash_delay = (us, args.get("count").and_then(|v| v.as_f64()).unwrap_or(1.0) as u32);
            ok(J::Null)
        }
        "slot.corrupt" => {
            // model only: one byte of the image in slot (1 A, 2 B) changed; the next judgement
            // of that slot fails (0067 item 4: at a start, a ROLLBACK, or the boot stage)
            let s = args.get("slot").and_then(|v| v.as_f64()).unwrap_or(0.0) as usize;
            match r.fw.slots.get_mut(s.wrapping_sub(1)).and_then(|i| i.as_mut()) {
                Some(i) => {
                    // restore: the byte back as it was (the next judgement passes again)
                    i.corrupt = !args.get("restore").map_or(false, |v| *v == J::Bool(true));
                    ok(J::Null)
                }
                None => err("slot.corrupt: no image in that slot"),
            }
        }
        "trial.sim" => {
            // model only: the next trial image keeps its network down (no self-confirmation)
            // the next trial image keeps its network down, or carries a class 2 fault: neither
            // confirms itself (0044)
            r.fw.sim_net_down = args.get("network_down").map_or(false, |v| *v == J::Bool(true))
                || args.get("class2_fault").map_or(false, |v| *v == J::Bool(true));
            ok(J::Null)
        }
        "atu.sim" => {
            // model only: how the next ATU tune cycle ends (result "tuned", "failed" or "none",
            // after_ms) and the ATU tune time (tune_time_ms; pending hardware, P-ATU-1)
            let res = args.get("result").and_then(|v| v.as_str()).unwrap_or("tuned");
            r.atu.sim_result = match res {
                "tuned" => Some(true),
                "failed" => Some(false),
                "none" => None,
                _ => return err(&format!("atu.sim: result {res}")),
            };
            if let Some(ms) = args.get("after_ms").and_then(|v| v.as_f64()) {
                r.atu.sim_after_us = (ms * 1000.0) as u64;
            }
            if let Some(ms) = args.get("tune_time_ms").and_then(|v| v.as_f64()) {
                r.atu.tune_time_us = (ms * 1000.0) as u64;
            }
            ok(J::Null)
        }
        "state.dump" => ok(J::obj(vec![
            ("session_owner", r.session.as_ref().map_or(J::Null, |s| J::Str(s.owner.to_string()))),
            ("tx_arm_state", J::Num(r.arm.word() as f64)),
            ("token", J::Num(r.token as f64)),
            ("keyed", J::Bool(r.tx.keyed)),
            ("resets", J::Num(r.resets as f64)),
            ("ip", J::Str(Ipv4Addr::from(r.cfg.ip).to_string())),
            // 0121 (T-B3-36): the address in use, the one the store holds, and the times of Set IP's store writes
            ("addr", J::Str(r.addr.0.to_string())),
            ("stored_addr", J::Str(r.mgmt().setip_stored.map_or(r.cfg.ip, |a| a.0).to_string())),
            ("setip_writes_us", J::Arr(r.mgmt().setip_writes.iter().map(|t| J::Num(*t as f64)).collect())),
        ])),
        _ => err(&format!("fixture:{op} not offered")),
    }
}
