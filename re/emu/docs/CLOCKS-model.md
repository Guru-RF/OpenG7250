# Clock model (Main)

`models/csharp/G7250Clocks.cs` (`sysbus.clocks`), loaded by `product_run.py`
and `m1_run.py`. Source: ST RM0468 (public), RCC chapter.

## Why

Renode 1.17's STM32 timers count from a fixed input frequency set in its
platform description (250 MHz) and do not follow the RCC; SysTick counted from
a fixed NVIC frequency the runner set (275 MHz, the stock image's PLL clock).
A product image at the reset clock (HSI 64 MHz, all prescalers /1) therefore
saw its timer clock 3.9 times and SysTick 4.3 times too fast. Found with the
first product images (2026-11-21); every timing-dependent product result
before the fix is invalid.

## What it models

Follows every RCC write (through the RCC hook of the watchdog model):
- sys_ck from CFGR.SW: HSI (64 MHz / HSIDIV), CSI (4 MHz), HSE (`hseHz`,
  default 25 MHz: a model parameter for the stock regression only; the HSE of
  the board is not recorded, his/10), PLL1_P (source from PLLCKSELR, DIVM1,
  DIVN1, DIVP1, FRACN1 when PLL1FRACEN);
- the core clock (D1CPRE): SysTick input (NVIC frequency) and, in product
  runs, the CPU's instruction rate (PerformanceInMips = core MHz). Stock runs
  keep Renode's default rate (`setCpuRate: false`): the timers do not depend on
  it, and the fully logged stock boot would otherwise take far longer;
- hclk (HPRE), the APB clocks (D2PPRE1, D2PPRE2) and the timer kernel clocks
  by the TIMPRE rule (TIMPRE = 0: the APB clock if its prescaler is 1, else
  twice it; TIMPRE = 1: hclk if the prescaler is 1, 2 or 4, else four times the
  APB clock) for TIM2–7, 12–14 (APB1) and TIM1, 8, 15–17 (APB2).

## ADC clocks (2026-12-20)

PLL2 P and PLL3 R (PLLCKSELR DIVM2, DIVM3 from the same source as PLL1; PLL2DIVR, PLL3DIVR N, P, R; their fractional
parts with PLL2FRACEN, PLL3FRACEN; 0 while PLL2ON or PLL3ON is clear) give the ADC kernel clock as RCC_D3CCIPR ADCSEL
chooses it (00 pll2_p_ck, 01 pll3_r_ck, 10 per_ck from RCC_D1CCIPR CKPERSEL: hsi_ker_ck, csi_ker_ck, hse_ck), and
adc_sclk (sys_ck, or sys_ck / 2 when HPRE is set); both go to the ADC model at every RCC write (docs/ADC-model.md).

## Own timers (TIM2–5, TIM12–14; basic TIM6, TIM7)

`models/csharp/G7250Tim.cs` with `platforms/g7250_main_tim.repl` replaces
Renode's `STM32_Timer` for these instances in product and stock runs. Renode's
timer keeps internal counters per compare channel created with the platform
frequency, and a peripheral reset through the RCC restores that frequency; the
first product images used TIM12's compare channel and ran 3.9 times fast even
with the clock model. The own model per RM0468: CR1 (CEN, UDIS, URS, OPM, ARPE),
DIER, SR, EGR (UG, CCxG), CNT, PSC (preloaded, active from the next update
event), ARR (preloaded with ARPE), CCR1–4 with compare interrupts, update
interrupt, one-pulse mode, 16 or 32 bit; counting in emulated time at the
kernel clock the clock model gives (`SetKernelClock`) / (PSC + 1). Not
modelled: down and center-aligned counting, slave and trigger modes, input
capture, PWM outputs on pins, DMA requests. The count runs on the kernel clock
without a pause and a register write moves only the next event. An earlier
version restarted the prescaler at each write and dropped the fraction of a
tick: an image that moves a compare register often ran slow (fw-01a108d, 71 to
118 writes per 65.536 ms: 75 to 194 ppm; a bench image with a write every 8 us:
5.2 %). Results of earlier runs with a ticker or a 60 s or 600 s limit ran up to
194 ppm slow in the image's time. (The fw-01a108d figures of the writes
and ppm, and those of the parity runs of 22 Nov 2026, rest on the reports sent
that day: their logs were lost in a power cut.) `firmware-tests/bench/timmono_test.c`
(T-EMU-24, `m1_smoke.sh` [9]) checks the count, the interrupt entries of a whole
run (none with CNT before its event) and the rate.

`G7250_TIM_DIAG=TIM12` (opt-in, only logs, slow): the events and accesses of
that timer in a ring, the time of a 16-bit tick-less driver (one period per UIF
and per CC1IF the image clears, the counter corrected by the parity of the
period), parity against the counter with no flag pending, backward steps, merged
flags, flags cleared unread, early entries, and every 128 overflows the writes
and reads with a flag pending; lines TIMDIAG and TIMRING in renode.log.

The basic timers TIM6 and TIM7 (2026-12-22, the coordinator's go for fw-m4's
KH1 backstop on a 1 ms basic-timer interrupt) use the same model as basic
timers: CR1 (CEN, UDIS, URS, OPM, ARPE), DIER (UIE), SR (UIF), EGR (UG), CNT,
PSC, ARR, 16 bit, the kernel clock from the clock model (APB1 timers);
interrupt lines TIM6_DAC 54 and TIM7 55 (RM0468's vector table; Renode's
stm32h7.repl wires its own timer6 and timer7 to the same lines, at a fixed
250 MHz). `firmware-tests/bench/tim6_test.c` (`m1_smoke.sh` [6]) checks UG and
UIF (rc_w0), one-pulse mode, 1 ms and 2 ms update interrupts against TIM2 over
100 ms (100 and 50, within one), TIM6 CNT counting between update events
(read live: around a short busy span it moves exactly as TIM2 does, within
2, at 8 phases of the period; 2026-12-24, for fw-m4's DL1 which times
services by TIM6 CNT; the machine's time advances in steps, so a span shorter
than a step read 0 on every timer alike until the read at the core's time
below), and TIM6 at priority
0x00 preempting a 5 ms EXTI15_10 handler at 0x80. Other timers (TIM1, 8, 15–17) stay Renode's, with
their frequency set by the clock model.

CNT and CYCCNT read at the core's time (2026-12-30, gate through the coordinator):
the machine's time, and with it the timers' counts and the DWT's CYCCNT, moves
only at a time sync, at the end of a run of translation blocks; Renode 1.17's time
source quantum is 100 us (its default; the runner sets none) and syncs also come at
timer events. Two reads inside one run read the same count: e423c215's DL1 vector
times by TIM6 CNT came out at 3.38 us an entry against 15.2 us between the same
entry and return by PC hooks, and b7b138d6's DL1 saw a stopped CYCCNT and shed
every DRDY edge. A PC hook ends a run, so a read right after one read true; that is
why a first fix that added the local time source's lead over the clock source (0
here: both are the synced time) seemed to work under hooks and did nothing without
them. The core's executed instruction count moves per instruction (a read log over
2 ms: five TIM6 reads of one entry at instructions 63570506 to 63571290, all at the
same synced time; between two syncs 14.5 us apart the count rose by 927, 64 a us).
Since then the core's time at a read is the last sync point's time plus the
instructions executed since it, divided by MIPS, never below the synced time. Every
timer and the DWT model take the sync point from the time source's own sync hook (the
instruction count and the synced time at each sync), so they all start from the same
point (2026-12-30: a base each instance kept from its own reads put a rarely read
TIM6 12 us ahead of TIM2 in tim6_test; with the sync point every pair agrees, and
TIM2's lead is 9.6 us mean, 20.8 us at most, under the 100 us quantum). Before the
first sync, or across a core clock change, the lowest (instructions - MIPS x synced
time) the instance has seen is the fallback.
After an idle wait (2026-12-30, 7cb933ef's DL1 fault 19: the core ran 7 instructions after
a sync, waited in WFI with no instruction, and the time source went 41 us on to the
interrupt without a sync hook) the core time from the sync point fell below the synced
time, every read took the synced time, which stands still until the next sync, and
CYCCNT and TIM6 read equal across the handler. So a read whose core time is behind the
synced time moves the sync point to itself (its instruction count, the synced time), and
the instructions after it count from there; at the next sync a core time already given
that is later than the synced time is kept as the new sync point's time, so the reads
never go back. The double count to keep out: 46fec538 took the later of the sync time
and the largest synced time seen and added every instruction since the sync, so the
instructions run before the time source moved on within a quantum were counted twice, and
the carry at each sync kept the excess; hds24's T-EMU-25 read a masked 4 s erase 4000059 us
on CYCCNT, TIM5 and TIM12 alike (they agree with each other, only the length shows it, so
T-EMU-25's 20 us length check is the guard). A core time may start from the synced time only
at the instruction count where it is taken, never from the sync point's count. The cost
of that rule (gate 605, N1): after a WFI wake the reads lag true time until the next sync,
in the short direction only (a read is never ahead from it), by at most the smaller of the
wait and the instructions from the wake to the first read over MIPS, since those
instructions run before the read that moves the sync point are not counted. T-EMU-96 (net_test's Fu: TIM7 interrupts waited for in WFI, two
CYCCNT and TIM6 reads in each handler) checks both directions. The sync point is one per
machine for every timer instance and the
DWT model (2026-12-30, hds24: kept per instance, 46fec538's largest synced time seen moved
only at that instance's own reads, and after an idle wait TIM6 and TIM2 gave two core times,
one tim6_test pair 7 of 8); T-EMU-96 also reads TIM2 after each TIM6 read, and TIM2 minus TIM6 stays the same; read side by side that passed on the per-instance models too, so its polled round waits on TIM2 alone (about 137 us) and reads TIM6 only in a pair after it, as tim6_test does (2026-12-31: on e0851993's models TIM2 minus TIM6 moved 1600 to 5328 ticks, on 22a6b71e's at most 2). A CNT read (TIM2 to TIM7, TIM12 to TIM14) adds the core's lead over the
clock source, in kernel clocks, to the synced count and holds the result below the
next event, so a read never shows a wrap or a match whose event has not run and CNT
and SR agree; the events, their times and every register write keep the synced
count, so no interrupt moves. DWT CYCCNT reads and writes use the core's time.
An access that does not come from the core (none in the product images) keeps the
synced time. `G7250_TIM_SYNCED_CNT=1` gives the old reads, of both, for A/B runs;
`G7250_TIM_LAG=1` logs the quantum once and, every 2^20 reads of a timer, the
lead's mean and maximum and the reads held below an event (TIMLAG lines).

## DWT cycle counter

`models/csharp/G7250Dwt.cs` (`platforms/g7250_main_dwt.repl`) replaces Renode's
DWT in product runs. Renode's counts CYCCNT at a fixed platform frequency
(250 MHz in stm32h7.repl), so firmware timing with CYCCNT at the 64 MHz reset
clock ran 3.9 times fast (fw-6ca08d1 reported its first TX path check at 781 ms
for about 0.20 s of emulated time). The own model: DWT_CTRL CYCCNTENA starts and
stops the counter, CYCCNT counts core clock cycles from the clock model
(`SetKernelClock`) in emulated time and is writable; DWT_LAR writes accepted; the
other counters and comparators are stored only. Resolution: until 2026-12-30 the
machine's virtual time step (the time quantum), not single cycles, so a busy-wait
on CYCCNT saw time move in those steps; since then the core's time (one instruction
a cycle; see the timers above). Over a masked erase polled from RAM (T-EMU-25, 64 MHz) it
agrees with TIM5 and TIM12 within 10 us between any two reads, 4 s and 8 s
stretched, with an error flag, and up to the watchdog reset of a never-ending
one. It wraps at 2^32 cycles (67 s at 64 MHz, 7.8 s at 550 MHz). Checked on fw-cbe8687: CYCCNT / 64 equals the emulated time
(8 905 347 us against 8 905 222 us).

## Not modelled

Clock switching delays, HSI/CSI calibration, PLL2/PLL3, kernel clock
selections other than the timers', LSE/LSI accuracy.

## Self-test

`firmware-tests/bench/clock_test.c` (product-style at 0x08020000, main loop in
WFI): TIM2 at a 1 MHz count toggles PB0 every 50 ms, SysTick at 1 ms toggles
PB1 every 50 ticks, TIM5's compare channel 1 toggles PB2 every 50 ms; the
runner trace measures all three: 50.0 ms each in emulated time (without the
model: TIM2 12.8 ms). With a product image (fw-dffed29) the image's own
"alive" lines come at 10.19 s for 10 s (boot about 0.2 s). `m1_smoke.sh` [8].
