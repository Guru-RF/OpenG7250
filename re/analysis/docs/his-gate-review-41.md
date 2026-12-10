# HIS gate review 41 — clean-room check of fw/v2-m4 6b266ad7..87b176a3 (the emulator DDC0 build)

Asked by openg7250 on 2026-12-10. There are two questions:
1. Does the range carry any hardware fact beyond his/next d3da8b9e and
   review 36's cleared answers?
2. Does the FPGA bus gate open only with the emulator's identity?

The range, all with the on8st noreply address as author and committer:
- 9a082053: the merge of fw/v2-m3 8832b4cf. Empty under `--cc`.
  - 8832b4cf is the one m3 commit between reviews 34 and 39, and only adds
    the HIS 10 citation for the 0x3F8 word (review 33).
- c5b0b692, 227058ce, c0a7cb2e, 87b176a3.

The diffs are in `.work/clean-room/r41/`.

## 2. The bus gate

`fpga_gate::permit()` makes every FPGA bus permit, the DRDY interrupt's
included. `BusPermit` is sealed.

| Build | `permit()` | Opens? |
| --- | --- | --- |
| release, measurement, emu-keys | `CLEARED`, which is `None` | never |
| emu-ddc0 (`emulator-fpga-bus`, set only by the app's `emu-ddc0`) | `emulator_permit(EMULATOR, identity_word, …)`: reads 0x58024BFC **at every call** and opens only if `may_key(word)`, the emulator's identity | only on the emulator. The Main reads 0 there (HIS 10), so the gate stays closed on a radio however the image got there, and the build logs it once per start. |

Further guards around it:
- `emulator-fpga-bus` is refused at compile time with `measurement` and with
  `emu-keys`.
- `EMULATOR` and `EMULATOR_PRX2` exist only under that feature, or in tests.
- forbidden.rs pins the feature's two definitions.
- build.sh builds emu-ddc0 in its own target dir, with nothing in out/.
- check-no-test-text.py counts both features as test features.

**The bus gate opens only with the emulator's identity.**

## 1. Hardware facts

| Value | Source | Result |
| --- | --- | --- |
| `EMULATOR`: STB and CMD active-high, DRDY rising | HIS 80 (MEDIUM), and the model takes them so | HIS |
| command latched on STB rising with CMD high | "the model's choice", as cleared in review 36 L1 | model |
| set-up, strobe width, turnaround 0 | 0134 H1, the model checks no timing; "never the radio's (F4-Q1 stays open)" | model |
| `EMULATOR_PRX2`: byte 23 the rate index (the frame writes the whole byte, 0 to 3), byte 0 and bytes 9–18 zero, other word and offset 19 zero, DDC0 word at offset 1 from the host, I then Q, no transmit bit | 0134 H2–H6 and review 36's cleared answers; each marked as the model's, "never the radio's" | model |
| rates 192, 96, 48 kS/s offered, 384 not | HIS 80 rate table; spec P-NET-1 | HIS, spec |
| c5b0b692, 87b176a3 | feature plumbing, logging; `rx::hold_begins` marks the key or unkey hold for the DDC0 ring (B11.7, f4f38b4) | ours |

- In this build `EMULATOR_PRX2` byte 0 is 0, and the 0x01 builder refuses a
  frame with a transmit bit. HIS 80's safety rule, that byte 0 may hold a
  transmit enable, is therefore kept even on the emulator.
- The radio's P-RX-2 is never read in this build: `p2.rs` takes the build's
  value in place of the set's.
- No factory sequence, value or timing. The zeros are ours, not stock.

**fw/v2-m4 6b266ad7..87b176a3: CLEARED.** No hardware fact beyond his/next
d3da8b9e and review 36's cleared answers. The FPGA bus gate opens only with
the emulator's identity, read at every permit.
