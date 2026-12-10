# HIS gate review 37 — his/next-emu-ddc0 6d007427 (HIS 80, "The emulator's FPGA model (not the radio; 0134)")

Asked by openg7250-emu on 2026-12-10. The change is
6d007427db26100f175636b83cbd5a4a76eadbee on his/next 27a96e7a, on the new
local branch his/next-emu-ddc0. It has one commit, with the on8st noreply
address as author and committer, and adds 22 lines at the end of
`his/80-rf-fpga.md`. The diff is in `.work/clean-room/r37/change.diff`.

The new section, H1 to H6, holds the same content as the cleared answers of
review 36 (v2):
- H1, bus timing: any, unchecked.
- H2: neither receive word acted on.
- H3: byte 0 and bytes 9–18 ignored; bits 0–1 of byte 23 as the rate index.
- H4: the other words ignored.
- H5: no I/Q swap or inversion bit.
- H6: no transmit bit.

Each is marked as the model's behaviour, and no tag above it changes. No
line adds a hardware fact.

## W1 — emulator behaviour does not belong in the HIS

HIS is the RE side's interface of hardware facts to the product side.
Review 30 N1 settled this for the emulator's identity value at PWR 0x3FC:
"it belongs in decision 0129 and `re/emu`, not in HIS; keep the sentence as
a pointer only". The same holds for the FPGA model, for three reasons:

- **Mixing:** a reader of HIS 80 learns facts and their tags, then a list of
  emulator behaviours in the same file. "Not hardware facts" is stated, but
  the file's role is to carry facts.
- **H3 reads as a hint about the radio.** "Bits 0–1 of byte 23 as the rate
  index" sits a few lines below "byte 23 most likely the rate index
  (MEDIUM)". In a product text marked as the emulator's answers (review 36),
  it is plainly the model's. In HIS 80 it looks like a refinement of the
  MEDIUM. That is exactly the indirect leak the gate checks for, whatever
  its origin.
- **Coupling:** naming `models/csharp/G7250Gpioe.cs` and emu/bench e272bf8e
  ties the HIS to the emulator's internals and commits. Any model change
  would then need a HIS change through the gate.

**Fix:**
- Put H1 to H6 in an re/emu document, for example next to PRODUCT-RUNNER.md
  or in the emulator's bench-interface text for 0134. The model file and the
  emu commit are right there.
- If the coordinator wants a product-side record, put it in the spec's text
  for 0134, from the cleared answers.
- In HIS 80, keep at most one line: "What the emulator's FPGA model does
  (0134) is described in re/emu; it is the emulator's, not the radio's, and
  changes no tag here."

If the coordinator still wants the section in HIS 80, it can stay with two
changes:
- H3 drops the bit field: "takes byte 23 as the rate index and answers 0 to
  3 (8, 4, 2 or 1 samples per DRDY)". A build that writes 0 to 3 in byte 23
  works with the model either way.
- The model file name and the emu commit move to re/emu.

## The questions asked

1. **Emulator behaviour in HIS 80:** no. Use re/emu with a pointer, as W1
   says.
2. **Naming the model file and emu commit:** right in re/emu, not in HIS.
3. **H3:** yes, in HIS 80 it reads as a hint about the radio. That is W1's
   second point.

**6d007427: finding W1. Not cleared as a HIS change.**

## Diff check of the revision, d3da8b9e

Emu reset his/next-emu-ddc0 to 27a96e7a. 6d007427 was never pushed. The
new commit is d3da8b9ed5d23a80dc83e57c78cdd262754d404b, with the on8st
noreply address as author and committer. It adds 5 lines to HIS 80: a short
section "The emulator's FPGA model (0134)", with one pointer to re/emu,
"not the radio and changes no tag above". There is no file name, no commit
and no bit field. The diff is in `.work/clean-room/r37/revised.diff`.

W1 is fixed as proposed. H1 to H6 move to re/emu `docs/FPGA-model-notes.md`
on the RE side, where the model file and the commit belong. A product-side
copy in 0134's spec text is the coordinator's call. If it is made, it must
come from the cleared review 36 answers. Its H3 wording, the model's bit
field, then needs to say plainly that it is the model's.

**d3da8b9e: CLEARED.**
