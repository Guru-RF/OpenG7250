# HIS gate review 565: fw/v2-m4 99e5f0af..b7b138d6 (the DWT step)

Verdict: **CLEARED**, no findings, three notes. Cleared fw/v2-m4 head: b7b138d6. N1 is a condition on any image of this line: one of the emu runs reset the processor under the fail-safe.

## Range
- 99e5f0af is an ancestor of origin/fw/v2-m4 b7b138d6. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+176 -27): main.rs, rx.rs, wakes.rs, forbidden.rs and fpga_gate.rs.
- Saved in .work/clean-room/r565/.

## Scans
- Diff token scan: no hits beyond the hex seeds.
- Message scan: TIM6, EXTI, Exti and MHz. These are peripheral names, plus the HSI's 64 MHz, a datasheet value already in the product (console HSI_HZ, forbidden.rs 1427). No crystal is involved (D1).
- stock, V1.0.1, V2.0.1, factory: 0.
- **Removed asserts:** seven TIM6-form DL1 pins. Eleven replace them, pinning:
  - dl1_entry_us and dl1_cycles_us verbatim;
  - the unit and its compile-time check;
  - the once-a-power-on report and its call after the roll;
  - that dl1_enter and DL1_T0 are gone;
  - dl1_leave(cycles) verbatim;
  - ExtiEnter's cycle store and ExtiLeave's wrapping span, one each.

  The new pins are stricter than the old ones.

## Full line (fw-m4's log for b7b138d6)
- ==COMMIT== b7b138d6f889.
- 325 "test result: ok", 0 FAILED, 12 CLIPPY-OK, FULL-LINE-OK twice, 13 ==RUN==.
- rgate: ended DONE code 0.
- Flash: A and B each 224956 of 262144, +48 padded on 99e5f0af. Margins 112 and 144.
- The release compare by function (fw-m4's, in the commit): EXTI15_10 262 to 248 bytes, rx::dl1_report new (60), the main task's poll +4, .rodata +24, .bss +2. See N3.

## Content, against my DWT conditions
- **(1) Fail-safe.** drdy_cycles_us treats a 0-cycle span as DRDY_VECTOR_CAP_US, never as 0. A host test shows the next edge is shed.
  - dl1_cycles_us latches DL1_CLOCK_STOPPED, with a single store site (pinned).
  - dl1_report runs once a second from main after wakes::roll and writes one console line, once a power-on (the SAID swap). 357e1353 later replaces the line with the management fault. See N2.
- **(2) The unit.** DL1_CYCLES_PER_US = console::CORE_HZ / 10^6, with a compile-time assert that it is exact and non-zero.
  - CORE_HZ = HSI_HZ = 64 MHz is tied to the clock set-up by forbidden.rs's existing pins (1567 to 1582: the core on the HSI, undivided, no PLL, no HSE).
  - With no HSE there is no clock-security fallback that could change the rate.
- **(3) Wrap.** Spans are taken with wrapping_sub, and a host pin covers ExtiEnter at 2^32 - 50 against ExtiLeave 30 cycles past 0. Slices stay on the backstop's 1 ms counter alone. An entry's span is wholly on the cycle counter: there is no TIM6 read of the vector's own (DL1_T0 is gone, pinned).
- **The differential test** runs 040ac513's TIM6 accounting against this one on one true clock: 200 runs of 2000 entries, storms to 985 us an entry, gaps of several slices.
  - Entry time agrees within 1 us.
  - Kept vector time agrees within 1 us an entry since both buckets were empty.
  - Admits differ in under 1 % of entries, each near the cap.
  - The slice and the service's time are equal.
  - Entries of 1 ms or more are read whole on cycles. TIM6 read them short by whole ms, so this also closes an old blind spot of the cap.
- **(6) 564 N2, closed.** A unit pins that with the reader off a pending edge is cleared unserved at the first look, before any cap test.

## N1: the IWDG reset under the fail-safe (a condition on the line)
- My condition (31 Dec) is that a stopped counter at 192 kS/s sheds every edge, reports once and never resets.
- On emu, with stale CYCCNT, this image sheds every edge (T-B6-09: 0 packets, as intended). But openg7250 reports the IWDG reset in 1 of 3 probe-off runs, cause under investigation. The "never resets" part is not met on this image.
- The code shows no cause I can name. The fail-safe sheds with the line's pending bit cleared, and an all-shed vector costs about 8 % of the core.
- So this commit clears as code. But no image of this line is a keying candidate until the reset's cause is found and fixed, or the reset is shown gone over whole sessions, probe off, on that image (my keying list, item 4).

## N2: the stop is on the console only here
- My condition was a report over management, not only the console. That comes with 357e1353 (INTERNAL_ERROR 19, dl1-cycle-counter, spec 9686ae02), which I check there.

## N3: the release compare is fw-m4's, on a local build
- The compare's figures are from a local build (+64, about 224972). The full line's padded total is 224956 (+48).
- I re-check by symbol on the next image set from this line that only EXTI15_10, dl1_report and the main poll changed.

## Clean-room
Our own firmware's interrupt accounting on the core's cycle counter, and host tests. The only hardware value is the HSI's 64 MHz, already in the product. No stock behaviour.
