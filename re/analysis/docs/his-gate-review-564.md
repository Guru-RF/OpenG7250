# HIS gate review 564: fw/v2-m4 9741007a..99e5f0af (the cheaper DL1 vector on TIM6)

Verdict: **CLEARED**, no findings, two notes. Cleared fw/v2-m4 head: 99e5f0af.

## Range
- 9741007a is an ancestor of origin/fw/v2-m4 99e5f0af. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+197 -8): board/app/src/rx.rs, crates/safety/src/fpga_gate.rs and crates/layout/tests/forbidden.rs.
- Saved in .work/clean-room/r564/.

## Scans
- Diff token scan: TIM6 and EXTI only, peripheral names already in the product.
- Message scan: the same names. stock, V1.0.1, V2.0.1, factory: 0.
- **Removed asserts:** one. The serve loop's forbidden pin is rewritten to the new order (the pending look, then the cap's test when there is something to serve). It is not weakened: the whole loop body is still pinned verbatim, as is the shed path's pin before it.

## Full line (fw-m4's log for 99e5f0af)
- ==COMMIT== 99e5f0afc5c5.
- 325 "test result: ok", 0 FAILED, 12 CLIPPY-OK, FULL-LINE-OK twice, 13 ==RUN==.
- rgate: ended DONE code 0.
- Flash: A and B each 224908 of 262144, the same padded total as 9741007a.
- .text moved by -16, so rule 439's function compare applies. fw-m4's compare: only EXTI15_10 changed (280 to 262 bytes; its padding +16). See N1.

## Content
- **(i) The second-block test only when a second edge is pending.** drdy_first runs first. With serve true and k != 0, the cap's test can break before `if clear`, so a second edge over the cap stays pending for the next entry's admit, as before. With nothing pending, no block is read in either order.
- **(ii) dl1_leave's work folded:**
  - drdy_carry returns busy_us at once when no slice is gone. That is the same value as before, since 0 gone subtracts 0.
  - drdy_spent_us uses a compare instead of `% 1000`. It is host-tested equal over all 10^6 pairs from 0 to 999.
- **The differential test.** 040ac513's accounting is kept as it was in the test module. That version and this one run side by side:
  - over 400 sequences of 3000 entries each: slice changes, gaps of 2 to 7 slices, entries across a slice end, storms of 600 to 1100 us, and the first entry after power-on;
  - with the same admit, second-block decision and kept times asserted at every entry;
  - with every case asserted as met (admits, sheds, seconds, crossings, gaps, over-cap);
  - with the carry, admit and leave also checked equal over their edge values, the wraps included.
- **Pins:**
  - **(2):** the cap sees the carried time plus the slice's own entries at every admit, with nothing put off. 500 us carried, then entries of 100 us: the fourth is shed, as on 040ac513.
  - **(3):** the test is skipped only with no second edge pending, and decides as before just under the cap and at it.
- **The one behaviour change, named in the commit:** with the reader off (a stop under way) and a second edge pending, the first look now clears the edge. Before, the cap's test could leave it pending. With the reader off, an edge is never served in either case, so no sample is lost that would have been read. See N2.
- **The radio margin and the emu TIM6 under-read are stated in the commit.**
  - On a radio, the service alone is about 480 of the 500 us budget a ms, so 192 kS/s sheds there at normal load.
  - On emu, DL1's budget and cap act about 3 times larger in instructions, so emu does not exercise them. The cap's storm action rests on host tests.
  - This matches my 31 Dec note: emu DL1 storm rows are not DL1 evidence.
- **The emu figure:** T-B10-56 26.6 % and -57 27.2 % like-for-like (old TIM6 model), against 040ac513's 31.5 %. That is still over 0149's 18 %, so this image does not key and is not a keying candidate. It is a step on the TIM6 line.

## N1: the release compare is fw-m4's
- The release ELFs are not on this machine. On the next image set from this line I check by symbol that EXTI15_10 is 262 bytes and every other function is equal to 9741007a's.

## N2: the reader-off change has no test of its own
- The behaviour change rests on drdy_first's existing reader-off unit (fpga_gate.rs, "a stray pending bit cleared") and the new order pin. The differential test's model has no reader-off case.
- A unit with the reader off and a second edge pending at the cap would pin it directly. fw-m4 can fold it into the next DL1 commit; it does not block this one.

## Clean-room
Our own firmware's interrupt accounting and host tests. No stock behaviour; no hardware value added.
