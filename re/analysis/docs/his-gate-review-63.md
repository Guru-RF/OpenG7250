# HIS gate review 63: fw-m4's local 1f3b4376 (DRDY's EXTI line never masked), before push

- Date: 2026-12-12. Reviewer: openg7250-gate. Asked by openg7250.
- Base: his/next 447ddb9e.
- Change: 1f3b4376, local in g7250-fw-m4 and not on origin. Its parent is 42e9c259, the
  head of origin fw/v2-m4.
- Author and committer: ON8ST, 258096273+on8st@users.noreply.github.com.
- Gap included: the last cleared head of fw/v2-m4 is c0672dec (review 61). Between it and
  42e9c259 are 75b9f2e6 and 42e9c259, on origin and not yet reviewed.
- The diffs are in `.work/clean-room/r63/`.

## The gap: 75b9f2e6 and 42e9c259

- **75b9f2e6:** fw-m2's nits on 85e3b57f and c0672dec. Counts of failed deferred sends.
- **42e9c259:** the console's load line every 10 s while DDC0 streams
  (mgmt::load_report_due).

Both are product logic. They name no pin, no register and no stock behaviour.
**CLEARED.**

## 1f3b4376

| Part | Content | Basis | Ruling |
|---|---|---|---|
| Lines used | EXTI line 10 is DRDY; line 13 is the CH394 INT, both on EXTI15_10 | HIS 80: DRDY on PE10, which can raise EXTI10. HIS 40: INT# on PC13. A pin's EXTI line number and the shared EXTI15_10 vector are in the public reference manual | passes |
| Registers | EXTI CPUPR1 (`pr(0)`), IMR1, written 1 to clear | Public RM register names, through embassy's PAC. No stock value | passes |
| Handler order | DrdyHandler first, by line 10's pending bit; then embassy's handler (line 13); then DrdyAfterEmbassy, which unmasks and serves an edge that embassy took | The product's own design, and how the embassy crate works (it masks the lines it finds pending) | passes |
| Basis of the change | An edge on a masked line is lost, on emu's EXTI model (Renode's STM32H7_EXTI, probed by emu). The commit message says the chip's own behaviour (RM0468) is not relied on | Emulator behaviour, labelled in the commit message, in fpga.rs and in rx.rs. The fix works whichever way the chip behaves, and the host test covers both | passes, except N1 |
| Host test | A model of line 10 with `latch_masked` false and true | Product test | passes |

No RE fact enters beyond HIS 80 and HIS 40. There is no stock-firmware sequence. FACTS
are not touched.

**Nit N1 (labelling; fix before or with the push, no new review needed).** The doc comment
of `fpga_gate::drdy_first` says "(the H7's pending bit of a masked line is not set by the
edge)". That states as a fact about the chip what rests only on emu's EXTI model. The
commit message and rx.rs say the chip's behaviour is not relied on. Change it to "on emu's
EXTI model (Renode), the pending bit of a masked line is not set by the edge; the chip's
behaviour (RM0468) is not relied on".

The test model's comment "EXTI line 10 as the H7 has it" should likewise read "EXTI line 10,
for both behaviours" or similar. Either line, as it stands, could be quoted later as the
chip's behaviour. This is not a leak: nothing stock-derived is in it, and the MCU's
behaviour is a public-manual matter. It is a source-labelling slip.

## Verdict

**CLEARED**, with nit N1. 1f3b4376 may be pushed, and so may the gap 75b9f2e6..42e9c259,
which is already on origin. N1 is a comment-only fix and can follow in the same push or
the next commit, without another gate review.
