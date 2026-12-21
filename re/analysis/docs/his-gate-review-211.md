# HIS gate review 211: image set 943d0290

Requested by openg7250 on 2026-12-21. The set was built at 943d0290 (fw/v2-m1 and
fw/v2-m4, cleared in review 210) in one rgate job: --repro with the three
emulator-only images, exit 0. The build log is fw-m4's
.work/logs/build-943d0290-set.log. The check script is .work/clean-room/r211/imgcheck.py,
review 207's with the id and the 17 given hashes changed.

## Sums
- shasum -c, in both the shared copy and fw-m4's copy:
  - repro: 26 of 26, the switch-back pair in test/ included;
  - emu-keys: 8 of 8;
  - emu-ddc0: 8 of 8;
  - emu-keys-ddc0: 8 of 8.
- The sums files are identical between the two copies, for all four sets.
- All 17 hashes in the request are in the sums files, the build log and the .raw.
- The only file whose hash is shared between sets is g7250-boot.elf.

## Build log and .raw
- No test text: 18. Out holds: 1. Refused product: 6. First install: 3.
- max_value lines: 36. "warning:" lines: 24, which are the known 12 warnings.
- check-ramfunc: 24, with no branch out of RAM.
- The .raw has "DONE code 0" and "==COMMIT== 943d029094b9a40862ddd34b2d226a9e997d6cb7".
- check-dtcm: DUC 8, RING 8, FAIL 0.

## BUILD.txt
Every set's revision is 943d029094.

| Set | Markers |
|---|---|
| repro | build_prf3 none |
| emu-keys | emu_keys_build true, build_prf3 mode1 |
| emu-ddc0 | emu_ddc0_build true, build_prf3 none |
| emu-keys-ddc0 | both markers, ddc0_keyed_max 48, build_prf3 mode1 |

## Bus listings
Four listings: BUS-LISTING-g7250-app-a and -app-b, in emu-ddc0 and emu-keys-ddc0.
- Each header's sha256 equals the sha256 of its ELF, and each says commit 943d0290.
- Each listing has 18 DSBs.
- Every DSB comes after a GPIOE store and its read-back: ODR at +20 after a BSRR store
  at +24, or MODER at +0 after a MODER store.
- Every DSB is followed by the dependent add chain.

At one site in each listing, the compiler put `it`, `movne` and `movs r4, #0` between
the ODR read-back and the DSB: str r4,[r3,#24]; mov.w; ldr r4,[r3,#20]; it ne;
movne.w; movs r4,#0; dsb sy; adds r4,r4,#1 twice. Review 207 noted the same placement.
These are register-only instructions, and the DSB still waits for the read-back.
So 18 of 18 in each listing. The bus routines are as at 4a77bf73, as expected: review
210's five commits leave them alone.

## Size
From size.txt of the shared images:

| Set | app-a flash | app-b flash | Warning |
|---|---|---|---|
| repro | 229028 (87.4 %) | 229076 (87.4 %) | none |
| emu-keys | 236628 (90.3 %) | 236660 (90.3 %) | WARN, as at 4a77bf73 |
| emu-ddc0 | 238148 (90.8 %) | 238148 (90.8 %) | WARN |
| emu-keys-ddc0 | 245732 (93.7 %) | 245764 (93.8 %) | WARN |

AXI RAM is 58.3 to 58.5 % in all four sets. The boot image is 34000 (25.9 %). The WARNs
are emulator-only images, so they are not findings.

## Verdict
CLEARED, no findings. The image set 943d0290 is cleared.

## Open items
- **O1** (note, not blocking): the request gives release slot A as 229044. That figure
  is the full-line test build in rgate-test-943d0290.log, where app-a and app-b are both
  229044. This set's own images are 229028 (app-a) and 229076 (app-b). At 4a77bf73 the
  test build and the set agreed (228772 both). So the two builds of one commit now
  differ by 16 and 32 bytes. Everything cleared here ties to this set's own sums, its
  BUILD.txt revision and its listings, so the difference does not touch the verdict.
  fw-m4 can say where it comes from; a build path in panic locations moving across an
  alignment step is a likely cause.
