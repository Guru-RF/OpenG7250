# HIS gate review 571: fw/v2-m4 b71738c9..357e1353 (the time-base stop fault, spec 9686ae02)

Verdict: **CLEARED**, no findings. N1 carries 565 N1's condition. N2 is a pre-existing point the stop makes reachable. 565 N2 is closed. Cleared fw/v2-m4 head: 357e1353.

## Range
- b71738c9 is an ancestor of origin/fw/v2-m4 357e1353. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+82 -14): rx.rs, forbidden.rs, fault.rs and fpga_gate.rs.
- Saved in .work/clean-room/r571/.

## Scans
- Diff token scan: no hits. Message scan: "latch" (as in the latched stop).
- stock, V1.0.1, V2.0.1, factory: 0.
- **Removed asserts:** three, each replaced by a stricter one:
  - the old console-line pin, now dl1_report's whole body, verbatim;
  - the store count (2, 3, 2), now (3, 3, 2) with the latched stop's bucket store named;
  - a 0 span as the cap, now as u32::MAX.

## Full line (fw-m4's log for 357e1353)
- ==COMMIT== 357e13536f1f.
- 325 "test result: ok", 0 FAILED, 12 CLIPPY-OK, FULL-LINE-OK twice, 13 ==RUN==.
- rgate: ended DONE code 0.
- Flash: A and B each 224740. B is -32 by padding, and the padded total is A's. Margins 328 and 360.

## Content, against spec 9686ae02 (A3.10, T-A3-83) and my 553
- **A 0-cycle span fills the bucket.** drdy_cycles_us returns u32::MAX, and leave's saturating add keeps it there, so every edge after it is shed and counted lost (b71738c9's shed count).
- **dl1_report.** Once a second, while DL1_CLOCK_STOPPED is set, it re-stores the bucket full and calls fault::raise_internal(DL1_CYCLE_COUNTER).
  - The latch is never cleared but by a reset (pinned: no store of false).
  - raise_internal keeps the first internal name and calls raise(INTERNAL_ERROR), which enters once: a unit shows five raises after the first as no new entry.
  - The fault's own paths then act: class 2, unkeyed and disarmed, TX blocked until a reset, logged, one console line, fault_19.
- **The vector's race with the 1 s store** costs at most one second's drain (750 us a slice), far under u32::MAX. It is named in the code.
- **DDC0 stops until the reset; the rest of receive and management go on.** A unit runs 10000 edges with spans true again from the 100th: all shed. After a reset an edge is served, and a stop that persists is found again at its first span.
- **No code stops CYCCNT.** A pin scans every code line: DWT_CTRL and DEMCR are written only in flash.rs (cycle_counter_on). That code is the board's, as I asked in 553: a debug probe writing them stops DDC0 by design, as the spec says.
- **The name.** "dl1-cycle-counter": 17 characters, lowercase, digits and dashes. It is not a stop code, so it is not held to their 12. A unit checks the form.
- **565 N2, closed.** The stop is now reported over management as INTERNAL_ERROR 19, not only on the console. The console line is "app: FAULT code 19 (class 2) entered", as tb's T-A3-83 counts it (review 557).

## N1: never resets (565 N1, still open)
- On emu, fault 19 entered once at 6.633 s on the stale CYCCNT (b609q), and DDC0 stopped, as intended.
- But the IWDG reset is still seen with the probe off (iw4, iw4p). My condition that a stopped counter never resets the processor is not met.
- No image of this line is a keying candidate until the cause is found and fixed, or the reset is shown gone over whole sessions, probe off, on that image.

## N2 (pre-existing, made reachable by this condition): the flash wait's bound rests on CYCCNT
- flash.rs wait_and_lock gives up past LIMIT_CYCLES, counted on CYCCNT. Until then it feeds the IWDG at every poll.
- With the cycle counter stopped, `wrapping_sub(t0)` stays 0. gave_up never becomes true, and the loop feeds the IWDG at every poll for as long as the flash stays busy.
- An operation that never ends, which B2.3 and 0081 point 2 bound by the watchdog, is then bounded by nothing: masked, in RAM, with the watchdog fed. The A3.6b sampler in the same loop also times its hold on CYCCNT.
- The stop is exactly the state 357e1353 now detects. The fault it raises is logged, so store flash work may well follow while the counter is stopped.
- **Fix, for fw-m4, not blocking this commit:**
  - the wait gets a bound that does not rest on CYCCNT alone (for example a poll count sized from LIMIT_MS at the fastest poll, or the TIM6 backstop's counter);
  - or the IWDG is no longer fed once the stop is latched;
  - or no store flash work starts while the stop is latched, with the fault's log kept in RAM.

  Then a host test or pin for each.

## Clean-room
Our own firmware's fault path and host tests. The DWT addresses are ARMv7-M architecture facts already in the product. No stock behaviour.
