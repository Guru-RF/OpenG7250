# HIS gate review 202: fw/v2-m4 ca81873b..f7a89436 (packet_power word loads, DUC lock time, embassy's EXTI handler only when pending)

Requested by openg7250, 2026-12-20. Range on origin, fetched. Cleared HIS base: his/next 4333c01a.

## Range

- ca81873b is an ancestor of f7a89436. There are three commits (378970a8, 6194083d, f7a89436),
  no merges, and author and committer are on8st on each.

### 378970a8: packet_power with word loads (Q1)

- Each pair of samples (12 bytes) is read as three big-endian u32 words. I and Q are moved to
  the top of a word and shifted down arithmetically. I checked the shifts by hand:
  - first sample: I is a>>8; Q is (a<<24 | b>>8)>>8, from bytes 3 to 5;
  - second sample: I is (b<<16 | c>>16)>>8, from bytes 6 to 8; Q is (c<<8)>>8, from bytes 9 to
    11.
  All four come out sign-extended from 24 bits.
- The payload is cut to n*6 bytes, so the remainder after the pairs is 0 or 6 bytes, and a lone
  sample is handled. SEGMENT is 48, so a segment holds whole pairs; the per-segment index j stays
  right either way.
- A host test checks equality with packet_power_ref, bit for bit. It covers:
  - 500 random payloads;
  - the 24-bit edge values in every I and Q, and in every pair;
  - a lone 0x01, 0x80 or 0xFF byte at every index;
  - every length from 0 to a packet + 13.
  The constants 0x9E3779B9... are the test's xorshift seeds, not hardware values.
- This is arithmetic on our own UDP payload format only, so it carries no HIS content.

### 6194083d: duc_lock_us_ps and duc_lock_max_us

- Inside DUC's lock, `push_with` is timed with two cycle counter reads and passed to
  `wakes::duc_lock`, which takes a sum and an atomic max.
- `roll()` rounds the sum down and the longest up.
- PASSES goes from 7 to 9, guarded by a const assert on Net.
- Three forbidden guards follow the timed form:
  - one push in duc_iq;
  - the power is taken before the lock;
  - the order of the length check, gap counter, part read and push.
  The guard "no f.push(p" still holds.
- The longest load line is now about 1485 bytes, under the 1500 bound and the 2048-byte ring.

### f7a89436: EmbassyIfPending (Q3), and the point asked about

- EmbassyIfPending reads EXTI PR1 once and calls embassy's handler only when bits 0 to 15 are
  pending. I read the vendored embassy-stm32 0.6.0 exti `on_irq`:
  - this chip has no RPR/FPR, so it reads `EXTI.pr(0)`, the same register EmbassyIfPending reads;
  - it masks `bits & 0xFFFF`;
  - it modifies `cpu_regs().imr(0)`, which here is EXTI itself, with `&= !bits`;
  - it wakes the wakers of `bits` and clears pending by `bits`.
- With bits = 0 that run changes no register value and wakes nothing. Skipping it leaves the
  same state and only removes an IMR1 read-modify-write, which narrows rather than widens any
  race with thread-mode IMR1 changes.
- An edge after the read pends the vector again, as an edge after embassy's own read always did.
- The host test models `on_irq` on random IMR1 and PR1 pairs (20 000 of them, one in four with
  lines 0 to 15 clear). It asserts that `embassy_needed` is true exactly when the run would change
  something.
- **The hand-written Binding (the point asked about).** `ExtiInput::new` requires
  `Binding<EXTI15_10, exti::InterruptHandler>`. The `unsafe impl` on Ch394IntIrqs claims that
  handler is bound, and it is: it is reached through EmbassyIfPending at every entry where it
  would act. That covers line 13 (the CH394 INT#), the line ExtiInput waits on.
  - The SAFETY note says this.
  - Gate 172 C2 pins three things: the exact binding text, the exact call in rx.rs (one
    `exti::InterruptHandler` there), and the impl text, with `unsafe impl` occurring once in
    net.rs.
  - So the claim cannot outlive its basis without a guard failing.
  - I accept it.

## Hardware content

The PR1 and IMR1 behaviour is from the chip's reference manual and the vendored embassy source.
No board fact, and no stock sequence, value or timing, appears. Lines 10 and 13 (DRDY and the
CH394 INT#) on EXTI15_10 were already cleared. The emu figures in the messages (tr15 PC samples,
the IMR1 write rate, the percentages) come from runs of our own images.

## Scans

- Token scan: hits only on EXTI and PR1, line 10 and line 13, CH394, the 0xFFFF line mask
  (embassy's) and the test seeds. None is a withheld item.
- Commit-message scan: 0xFFFF, CH394, EXTI, Exti and "register" (the PR1 and IMR1 register
  state). The same names.

## Test logs

fw-m4's rgate-test-378970a8.log, rgate-test-6194083d.log and rgate-test-f7a89436.log each show:
- "test result: ok" x294, FAILED x0;
- FULL-LINE-OK x2, ten ==RUN== and ten CLIPPY-OK;
- "rgate: ended DONE code 0", and ==COMMIT== at its own id.

## Observations for the count

- O1, which replaces review 201 O1: the longest load line is now about 1485 bytes, leaving about
  563 of the 2048-byte ring. Read review 194 O2's fill at the flush with this line. The next field
  added will need the 1500 bound raised again.
- O2: under DUC's lock, two cycle counter reads and an atomic add and max now run beside the
  copy. duc_lock_max_us includes them, which is a few cycles.

## Verdict

CLEARED, no findings. Cleared fw head f7a89436.
