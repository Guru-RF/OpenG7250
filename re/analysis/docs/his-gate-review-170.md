# HIS gate review 170

- Range: emu/bench eaf2e287..c950dd1e (one commit, no merges). eaf2e287 is an ancestor of c950dd1e.
- All changed files are under re/emu.
- Cleared HIS base: his/next 40d38eb1.
- Verdict: **CLEARED, no findings.** Cleared emu/bench head c950dd1e. Review 169's W1 is **closed**.

## The commit

c950dd1e adds a DUC FIFO to the FPGA model (G7250Gpioe.cs) and the read-only fixture duc.fifo (agent, benchnet.py, FIXTURES).

- It covers start, read, log and stop, the answer fields, the refusals, and the log events.
- Also in the commit: the m1_smoke step [2zzc] with tests/baseline/duc_fifo_check.py, runner self-check T-EMU-88, and doc counts.

## The basis of "one sample is 6 bytes of one transmit I&Q write"

- The 6 bytes are a cleared hardware fact. HIS 80 (40d38eb1), command table, row 0x03 reads: "TX I/Q write — two signed 24-bit values per sample". Two 24-bit values make 6 bytes, so the sample size has a HIS basis. G7250Gpioe.cs cites HIS 80 for it.
- No byte order, I/Q order or value meaning is claimed for 0x03. The model only counts bytes.
- "Whole samples only" (no carry across commands) is not in HIS 80. It is listed under MODEL ASSUMPTIONS in FIXTURES and in the C# comment, which is correct.
- The rest is also labelled MODEL ASSUMPTIONS, not hardware facts, in FIXTURES, FPGA-model-notes, benchnet.py and the C#:
  - the depth of 1048576 samples;
  - the drain from the key latch at rate_ksps;
  - the empty and underflow hold, and the resume.
  - HIS 80 gives no transmit FIFO, no DUC rate and no drain rule, and the doc says so.
- 192 kS/s is the protocol's DUC stream rate (spec), not a hardware fact.

## Other content

- The GPIO addresses 0x58020000 (port A) and 0x58021000 / 0x58021014 (port E, ODR) are public STM32H7 reference-manual facts. They appear only in re/emu code and tests (RE side).
- The pins PE8 (CMD), PE9 (STB) and D0–D7 are from HIS 80.
- The key latch (chain A's latch with its key bit, and PA10) is the existing key.log basis, cleared in earlier emu reviews.
- The fixture is read-only for the image: it only counts and drains, with no status and no stall. The image behaves the same with it on or off.
- No stock-firmware sequence, timing, value or default is used. The model does not copy what the factory image writes.

## Product side

- The product side gets only the FIXTURES interface text: actions, fields, refusals, and the model-assumption note.
- tb's testlist-format row (review 169) repeats that interface text and nothing more. No address, pin or bus format goes to the product side.

## Scans

- The token scan of `git diff eaf2e287 c950dd1e` gives 21 lines: GPIO names and addresses, chain A, the key latch, and TX I/Q.
- All are in re/emu, and all are either from HIS 80 or public MCU facts.
- The commit-message scan hits "latch" twice. Both refer to the key latch, which is cleared.

## Safety (0023, 0025)

This is an emulator fixture only and changes no firmware. Nothing changes for the image.
