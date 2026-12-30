# HIS gate review 566: fw/v2-m4 b7b138d6..5496b50b ((a): the permit by a scoped borrow)

Verdict: **CLEARED**, no findings, one note. Cleared fw/v2-m4 head: 5496b50b.

## Range
- b7b138d6 is an ancestor of origin/fw/v2-m4 5496b50b. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+150 -58): rx.rs, forbidden.rs, fpga_gate.rs and docs/tx-lock-audit.md.
- Saved in .work/clean-room/r566/.

## Scans
- Diff token scan: no hits. Message scan: EXTI only.
- stock, V1.0.1, V2.0.1, factory: 0. **Removed asserts:** none.
- Two forbidden.rs pins now read drdy_entry's body where the handler's body was. They are the same pins, moved with the code.

## Full line (fw-m4's log for 5496b50b)
- ==COMMIT== 5496b50b0d37.
- 325 "test result: ok", 0 FAILED, 12 CLIPPY-OK, FULL-LINE-OK twice, 13 ==RUN==.
- rgate: ended DONE code 0.
- Flash: A and B each 224772, -184 on b7b138d6. Margins 296 and 328.
- The release compare (fw-m4's): rx::WATCH out of .data (-56), net::run's task -144 (its WATCH reads folded), with_permit inlined into EXTI15_10 at an unchanged size, nothing else.
  - This is the change I accepted on 31 Dec. GET_STATS keeps rx_late and drdy_gap_max_us on the wire as 0 in a release (radio crate's get_stats tests), and WATCH comes back in a build with a cleared permit.
  - I re-check by symbol on the next image set, with 565 N3.

## Content, against my five adds
1. **A scoped borrow, not a cacheable &'static.** `with_permit<R>(f: impl FnOnce(&BusPermit) -> R)`: the closure takes a reference of any lifetime, so R cannot hold it and the permit cannot outlive the call (a compile error). It is used in rx.rs alone (pinned over all code lines).
2. **Sealed.** BusPermit derives Debug only, has no Clone or Copy by hand (pinned), and keeps a private `_sealed` field. BUILD_PERMIT_VALUE is a private static, named twice: its declaration, and its read in with_permit (pinned).
3. **The identity read per call, inside the scope.** In the emulator DDC0 build, with_permit calls emulator_open(identity_word, &CLOSED) on every call, and identity_word is a read_volatile (pinned, so it cannot be hoisted or merged).
   - emulator_open is shared with permit(), so the two cannot drift apart.
   - Host tests: the permit is lent with the identity; at the very next call with the Main's 0 it is not lent and CLOSED is set; it is lent again once the identity reads true.
4. **Release and meas unchanged.** permit()'s meaning is the same. With CLEARED None, with_permit returns None (host-tested in the release case), and DrdyHandler then clears line 10 without the bus, as before (pinned verbatim). No bus code runs on a radio. BUILD_WAITS' tests are unchanged.
5. **tx-lock-audit updated.** The "Make a BusPermit" row names with_permit and its terms.

## N1: a stale comment in drdy_entry
- The DL1 comment moved into drdy_entry still says the vector's count is "each timed on TIM6's counter" and runs "from ExtiEnter's TIM6 time to ExtiLeave's". Since b7b138d6 the vector's time is on the DWT cycle counter. Only the service's count and the slices are on TIM6.
- Correct the comment in the next commit on this line. The code and pins are right.

## Clean-room
Our own firmware's bus permit and host tests. No stock behaviour; no hardware value added.
