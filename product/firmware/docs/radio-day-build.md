# From measured values to build values (radio day, firmware side)

This is how a value measured on the radio day gets into the firmware. It covers where each value
goes, in which encoding, which checks and tests guard it, and how a rebuilt image is checked
before it is flashed. The spec is spec/draft 2d7c98c: Annex P (the freeze rule, Table P-1,
"Measurement build"), decisions 0094 (b), 0105, 0122, 0123 and 0125, and
`analysis/measurement-protocols.md` 0.1 and 0.7. The data files are g7250ctl's
(`product/tools/g7250ctl`, ctl/main 37b6ba9b).

## 1. Three kinds of value, three routes

| Kind (0094 (b)) | Values | Route | Built in? |
|---|---|---|---|
| Measurement build only (0123) | provisional P-RF-1 (chain A bit per band), P-RF-2 and P-RF-3 from protocol 0.7 | constants in `radio::provisional_rf`, feature `measurement` | yes, a measurement build only, never a release |
| Unit | P-RX-2, P-SEN-1, P-SEN-3, P-SEN-5, P-SEN-6, P-PWR-1, P-PWR-5, P-RF-2 (`calset::values::UNIT`) | the data file's `encoded`, written with `SET_CALIBRATION` (ctl `calibration add ... --entry ID=hex`) | no: each radio's stored set |
| Board | P-RF-1, P-RF-3, P-RF-4, P-RF-5, P-PWR-2, P-PWR-3, P-PWR-4, P-SEN-2, P-SEN-4, P-TIM-1, P-TIM-2, P-ATU-1, P-ANT-1 (`calset::values::BOARD`) | a spec change fixes the value in Table P-1 from the data file or the cleared HIS, then a firmware commit builds it in | yes, a release |

A board value is never written to the radio. A `SET_CALIBRATION` entry with a board id gets 48
(`unit_values_go_into_the_set_board_values_never_and_tx_bit_4_needs_both_0094_b`). For a board
value, ctl's data file has no `encoded`. Instead ctl prints the bytes for the spec change ("Its
Table P-n bytes, for the spec change: ..."). P-RF-path (0.7) is the one exception: its file
carries an `encoded` object, `{"P-RF-2": hex, "P-RF-3": hex}`, which is written to no radio.

**Encodings.** Every value is MSB first (B2.5), in the encoding of its Table P-1 row. ctl's
printouts still use the older table names: "Table P-4" for the RF, SEN and TIM rows and "Table P-3"
for P-PWR-2; Table P-2 is P-SEN-1's own layout. The bytes are the same. The firmware's decoder for
each value:

| Value | Bytes | Firmware decoder |
|---|---|---|
| P-RX-2 | flags, offset, other word (4), word 19 (4), then per rate: index, byte 0, bytes 9-18 | `g7250_safety::rx_frame::RxCal::decode` |
| P-SEN-1 | 10 + 24 n (detector, coupler, filled, N, supply c, n, then n sets of 6 constants) | `calset::PSen1::decode` |
| P-SEN-3 | threshold mW, `t_blank` µs, CW gap µs (3 × u32) | `calset::p_sen_3` (`calset::p4::p_sen_3`) |
| P-PWR-1 | n, then per set k (2-32) and k × (drive u8, power u32 mW) | `calset::p4::p_pwr_1` |
| P-PWR-5 | bias codes of channels 2, 7, 8 (3 × u16) | `calset::p4::p_pwr_5` |
| P-RF-2 | `t_settle` µs (u32), re-command before settled (u8) | `calset::p4::p_rf_2`; with P-RF-3, `calset::relay_timing` |
| P-RF-3 | mode (u8), `P_rf_off` mW (u32), `t_rf_off` µs (u32) | `calset::p4::p_rf_3`; `calset::relay_timing` |
| P-PWR-2 | 60 bytes, 15 fields (T1-T4 as i32) | `calset::PPwr2::decode` |
| P-SEN-2 | count, then per sensor kind, index, read period µs, response µs, detection ms | `calset::p_sen_2` |
| P-SEN-6 | count, then per sensor a linear law or a table | `telemetry::decode_p_sen_6` (no ctl encoder yet) |
| P-SEN-4, P-SEN-5, P-PWR-3, P-PWR-4, P-TIM-1, P-TIM-2 | their Table P-1 rows | `calset::p4::checker` (no ctl encoder yet) |
| P-RF-1, P-RF-4, P-RF-5, P-ATU-1, P-ANT-1 | no Table P-1 encoding: the firmware's own types | see section 3 |

`crates/radio/tests/ctl_encodings.rs` decodes one sample of each value ctl encodes, made by ctl's
own encoders, with these decoders and checks the fields. The samples are P-SEN-1 (one set and one
per band), P-RX-2, P-SEN-3, P-PWR-5, P-PWR-1, the P-RF-path pair, P-RF-3 in mode 0, P-PWR-2 and
P-SEN-2. If ctl's encoding changes, regenerate the samples (the generator is in fw-m2's
`.work/tools/ctlgen`, outside this tree) and that test shows whether the firmware still reads them.

## 2. After protocol 0.7: the measurement build

Order 0.1 step 3b: the unkeyed RF-path checks run with `RF_PATH_TEST` on a measurement build,
with the flag cleared and no session. Their values are then built in and the build is flashed
again, before any keyed step (0123).

**Inputs, from the 0.7 data file (`P-RF-path`, verdict pass):** they are built in unchanged.
The one derivation is ctl's (`measure rfpath`, checked by `measure check`): `t_settle` = the
longest settle × 1.1, rounded up; mode 1; `t_rf_off` = 98 750 µs − `t_settle`. The firmware
adds no margin of its own and only decodes the bytes.

| Constant (`radio::provisional_rf`) | Value | From the file |
|---|---|---|
| `P_RF_2: Option<[u8; 5]>` | P-RF-2: `t_settle` µs (u32), re-command before settled (u8, 0) | `encoded["P-RF-2"]`, hex to bytes, unchanged |
| `P_RF_3: Option<[u8; 9]>` | P-RF-3: mode (u8, 1), `P_rf_off` (u32, 0), `t_rf_off` µs (u32) | `encoded["P-RF-3"]`, unchanged |
| `CHAIN_A_BIT: [Option<u8>; 10]` | the chain A TX low-pass bit (0-6) of each `tx_band` entry; `None` for a band with no confirmed bit, which stays closed | `value.chain_a_bit`, in `record::TX_BANDS` order (`null` becomes `None`) |

`crates/radio/tests/ctl_encodings.rs` pins this route with a sample.
`provisional_rf::relays_with(&[], Some(&p_rf_2), Some(&p_rf_3))` gives exactly the timing of
`calset::relay_timing` on 0.7's two encoded values (`the_measurement_build_takes_0_7_s_encoded_pair_unchanged`).
The commit that builds the values in does not copy them by hand. `python3
tools/rf_path_fixture.py 3b/FILE.json --write` checks the file (a passing P-RF-path file, 5 and 9
bytes, bits 0-6) and writes the fixture `crates/radio/tests/rf_path_0_7.txt`: the file's name,
its SHA-256, the two encoded values and `chain_a_bit`. It also prints the three constants for
`provisional_rf.rs`. The test `the_built_in_0_7_values_are_step_3b_s_file_byte_for_byte`
(`tests/rf_path_0_7.rs`, measurement build) fails unless the constants equal the fixture byte for
byte. With no fixture it fails unless nothing is built in. `build.sh --measurement-image` writes
the same file name and SHA-256 into `out-measurement/BUILD.txt`, so the image names the 0.7 file
it carries.

**Wired (b4bc809).** In a measurement build, `p2.rs` sets the key path's relays at start and at
every calibration change from `provisional_rf::relays_of_set`. That uses the timing of a P-RF-2
held by the stored set (0123 point 2; `calset::held_value`), else 0.7's `P_RF_2`, with `P_RF_3`,
from `relays::RX_UNKNOWN`. Until both constants are built in, it is the release route
(`calset::relays_of_set`, which needs `BUILD_P_RF_3`), so there are no relays and every key is
refused. A broken value or a pair above 98.75 ms also gives no relays (`calset::relay_timing`).
`CHAIN_A_BIT` closes every band without a confirmed bit (`mgmt::write::closed_bands`,
`provisional_rf::closed_mask`).

**Guards:**
- The module and its constants exist only with the feature `measurement` (`radio/src/lib.rs`). A
  release has none of its code (`board/check-no-test-text.py` on every image of `out/`).
- Tests: `the_measurement_build_s_relays_come_from_0_7_s_encoded_pair_unchanged_and_a_key_waits_their_settle_0123`
  (the pair taken unchanged, the set's P-RF-2 first, a key waiting for the settle),
  `a_band_keys_only_with_its_confirmed_chain_a_bit_0123` (bits 0-6 only, bit 7 never),
  `under_the_measurement_flag_50_mhz_has_the_flag_s_cap_and_is_closed_only_by_c3_or_its_chain_a_bit_0128`,
  and the chain A bit 6 boundary test of e91fb21.
- `build.sh` runs the measurement build's host tests and builds it as a check
  (`cargo test -p g7250-safety --features measurement`, the same for `g7250-radio`).
- The measurement build still keys nothing while `BoardRf::key` writes no key sequence (the first
  compile-time assertion in `main.rs`, and `safety::keyseq` without E-PINS).

## 3. For a release: the board values

Each board value comes from a measurement protocol's data file (P-PWR-2 from 5, P-SEN-2 from 3,
P-RF-3 from 4) or from the cleared HIS (P-RF-1, P-RF-4, P-RF-5, P-ATU-1, P-ANT-1: 0.7's steps 5
and 6 go to the RE side and come back through the gate). **A spec change fixes the value in Table
P-1 first.** The firmware commit builds in exactly those bytes and cites the spec commit. One commit
per value; each commit also adds the id to `g7250_safety::freeze::BUILD_HOLDS`.

| Value | Where | Form | Checked by |
|---|---|---|---|
| P-PWR-2 | `calset::values::BUILD_P_PWR_2` | Table P-3's 60 bytes as ctl prints them (protocol 5) | `PPwr2::decode` in `values::build_value_ok` |
| P-RF-3 | `calset::values::BUILD_P_RF_3` | 9 bytes (protocol 4's mode 0, or mode 1) | `p4::p_rf_3`; `relay_timing` needs it with the set's P-RF-2, and `joins_build` (0119) judges the set's P-SEN-3 against it |
| P-SEN-2, P-SEN-4, P-PWR-3, P-PWR-4, P-TIM-1, P-TIM-2 | `calset::values::BUILD_P_*` | their Table P-1 bytes | `p4::checker` in `build_value_ok` |
| P-ATU-1 | `calset::values::BUILD_P_ATU_1` | bytes with no Table P-1 encoding yet (0122 (b)); the encoding comes with the spec change | only `is_some()` today: the spec change must give the decoder too, so the value is checked as P-PWR-2 is |
| P-ANT-1 | `regmap::P_ANT_1` (`AntParams`) | the firmware's type (the default antenna) | `is_some()` |
| P-RF-4 | `frontend::P_RF_4` (`RfSteps`) | the attenuator steps and their chain B bits | `is_some()` |
| P-RF-1 | none yet: the placeholder (each `tx_band` entry its own RF-path state, `relays::RX_UNKNOWN`) | by name in `BUILD_HOLDS` | none (`build_value_ok` is `None`) |
| P-RF-5 | none: a design fact | by name | none |

**What stops a release from being calibrated by mistake:**
- `values::build_holds`: an id counts only if it is in `BUILD_HOLDS` **and** its value is there and
  decodes. A listed id whose value is missing or broken does not count (fail closed).
- Record `tx` bit 4 and a run-time `Calibration` need every unit value of the freeze rule held in
  the stored set **and** every board id held by the build (`values::tx_bit_4`,
  `calset::measured_of_set`). Tests:
  `tx_bit_4_needs_every_unit_value_accepted_in_the_set_and_the_builds_part_m4_step_1`,
  `bit_4_needs_every_set_value_and_every_build_value_each_one_missing_clears_it`,
  `this_build_holds_no_part_of_the_rule_so_no_set_sets_bit_4`,
  `every_freeze_rule_item_is_needed_p_sys_9_and_p_tim_2_included`,
  `a_set_with_every_unit_value_of_the_freeze_rule_is_stored_but_this_build_answers_tx_calibrated_0_m4_step_1`,
  `p_atu_1_is_a_board_value_a_set_entry_gets_48_as_a_board_id_and_the_build_holds_it_0122`,
  `the_relay_timing_from_p_rf_2_of_the_set_and_p_rf_3_of_the_build_m4_step_3`.
- The second compile-time assertion in `main.rs` (`!freeze::build_holds_its_part()`) fails the
  build once `BUILD_HOLDS` holds the whole build part. It is removed only under review, together
  with the first (`!MEASURED.complete_for_tx()`), after the A3.9a key sequence is written (m4-plan
  M4 step 2; `docs/tx-lock-audit.md`). Until then, a build with every board value in does not
  link, which is the intended stop.
- The layout guard tests (`crates/layout/tests/forbidden.rs`) and `docs/tx-lock-audit.md`'s
  checklist hold for every such commit. Re-check the audit after the last value is in.

## 4. Checking a rebuilt image before it is flashed

**A release image (board values in):**
1. Commit, then on a clean tree run `./build.sh --repro`. It runs every host test (both builds),
   builds the boot stage and both slots at the fixed path, and runs the image checks (`check-ramfunc`,
   `check-faultmask`, `check-kept-ram`, `check-stack`, `check-dtcm`, `check-fault-vectors`,
   `check-safe-margin`, `check-no-test-text`, `check-size`). It then seals and checks with
   `g7250-imgtool`, packages, puts the packages through the radio's own stager (`built_packages`),
   and writes `BUILD.txt` and `SHA256SUMS`.
2. Build the same commit a second time with `--repro` on another builder (an rgate job) and compare `SHA256SUMS`: they must be the same, bit for bit
   (rustc 1.100.1).
3. Run the image on the emulator first (`docs/emulator-run.md`). `info` must give the new revision.
   Before any set is written, record `tx` bit 4 reads 0 and every arm is NOT_CALIBRATED.
4. Flash the `.g7pk` of the inactive slot through the update path (A1.8), or `g7250.elf` over SWD
   (F1, ON8ST's go). Check `info`'s revision against `BUILD.txt`.

**A measurement image (0.7's values in):** it is never in `out/`. `./build.sh --repro
--measurement-image` (or `G7250_MEASUREMENT_IMAGE=1`) also writes `out-measurement/`. That folder
holds the measurement build of the same commit for both slots:
- `g7250-app-a-measurement` is linked for slot A;
- `g7250-app-b-measurement` is the same build linked for slot B (feature `slot-b`), as for the
  release.

Each is sealed (`.bin`) and checked by `g7250-imgtool` as `app-a` or `app-b`. Both pass the image
checks of `out/` (ramfunc, faultmask, kept RAM, stack, DTCM, fault vectors, safe margin, size),
and `check-no-test-text.py` refuses each as a product image (their texts are on the script's
FORBID list). So no product check could take one for a release. The folder has its own `BUILD.txt`
(the commit and the 0.7 file with its SHA-256, and the line `measurement_build: true`, the
emulator runner's sign of a measurement folder for T-A1-104 and T-A1-106) and `SHA256SUMS`. The
build stops if that line is missing there, or if `out/BUILD.txt` carries it. It holds no image with the boot
stage and no update package. `out/` and its `SHA256SUMS` are the same with or without the option,
and a build without it removes an older `out-measurement/`. The host tests run in step 1 above.
Compare `out-measurement/SHA256SUMS` with a second `--repro` builder, as for `out/`, and write the
sums down next to the commit and the 0.7 file's name.

Before flashing, check on the emulator that `RF_PATH_TEST` answers. With the flag cleared, an arm
must still give no key, because `BoardRf::key` keys nothing until the keying build of step 3c.

**How it is flashed: route (a1)** (spec/draft 72d7ef6, `analysis/radio-day-checklist.md` 4.5,
agreed by fw). The boot record holds no digest or version of the image. So a valid image written
over the running slot starts as that slot's image, and the record stays as it is.
1. Before the flash, with this firmware running, read the running slot (`IDENTIFY` tag 23). Check
   that no trial is pending and no staging is open (`IDENTIFY` tag 9 and the update state idle,
   tag 10). With a trial pending, the next start could pick the other slot.
2. Write over SWD only that slot's range, with the image for that slot
   (`g7250-app-a-measurement.bin` for slot A, `g7250-app-b-measurement.bin` for slot B). Never
   write the boot stage or the store. Read the range back and verify it against
   `out-measurement/SHA256SUMS`.
3. After the reset, `IDENTIFY` tag 23 must name the same slot. The start log (`logs`) must hold
   fw's two lines, "measurement build: P-RF-2 ... P-RF-3 ..." and "measurement build: chain A bits
   ..." (fw 0bb3282), with the 0.7 file's values (`tests/rf_path_0_7.txt`). Those lines show that
   the values run. The checklist also asks for a version string ending in `-measure`. No reply
   carries one today (`IDENTIFY` and discovery give numeric versions), and the image header's
   revision field holds 16 bytes, which a 10-character revision with `-measure` overflows. This is
   reported as open. The keying build of step 3c takes the same route, and its start lines must
   show the 3b values.
4. Back to the release: the same SWD write with that slot's release image of the same release
   (`out/g7250-app-a.bin` or `out/g7250-app-b.bin`). The other slot keeps the release all along,
   but it starts only if the running slot's image is refused (A1.8 "Boot-stage refusals"), not by
   itself.

Right after the first install (A1.8a item 9), with no boot record, the boot stage picks slot A.
Writing the boot record by hand (route (a2)) is not done: the record is an entry of the store, the
same store that holds the calibration set.

## 5. The F1 test image (drill F1)

`out/f1/g7250-f1.elf` is the minimal test image of [HIS] HIS 90 step 4. It is never a product image: it has no image header, no store, no slot, no network and no update path. It goes on a radio only by SWD at the drill F1, with ON8ST's go, and only after HIS 90 steps 1-3. It is written from 0x08020000 into sector 1 only, with no mass erase. Sector 0 is read back before and after.

What it does, in order. `__pre_init` first sets the HIS 85 safe state within 20 us of the first instruction (PH9 high from reset is part of it). It then saves VTOR and PRIMASK as the vendor bootloader left them, turns interrupts off and sets VTOR to its own table. From there on no interrupt or fault runs vendor code. `main` reads the rest of what it reports before anything it reports is changed, then applies the whole safe state again, the TX path pins included, and sets up USART1 TX on PB6 for the report. It touches no other pin and writes no supply setting or flash. It reports on the debug console at 115200 8N1 (lines in `g7250_safety::f1`):
- the banner with the revision;
- `f1: start ...`: what the vendor bootloader left (F1-Q3, F1-Q4: PWR_CR3, RCC_CR/CFGR/CSR, the reset flags without clearing them, VTOR and PRIMASK as saved, CCR, NVIC_ISER, the IWDG);
- `f1: counter at 0x...`, then `f1: alive n safe state held` once a second.

During the safe state itself, the first part of `__pre_init`, VTOR and PRIMASK are still the vendor bootloader's: an NMI or a fault in those few microseconds runs vendor code. That is the cost of putting the safe state first.

The time bounds of `check-safe-margin.py` rest on a premise: the CPU at 64 MHz at the first instruction (HSI, the reset clock). The boot stage and this image at 0x08020000 are entered from the vendor bootloader, whose clocks at the jump are not known ([HIS] HIS 10, F1-Q4). A slower core clock scales every bound, the 20 us of the safe state and of the fault path included. The checker prints this premise with its bounds:
- the safe state alone;
- for this image, the safe state with `__pre_init`'s tail (VTOR and PRIMASK saved, interrupts off, VTOR set), reported apart with no limit.

The `f1: start` line's RCC_CR and RCC_CFGR give the clock at entry. Whether and how the radio day checks it against the premise is spec's step.

The counter `G7250_F1_COUNTER` can be read over SWD at the address printed. The watchdog is only reloaded, never started. CHIPV (F2-Q2) is not read here: the pins of the network chip are not the test image's (HIS 90 step 4). The product image reports it at its first run after F1 (`net: CH394 answers, version register 0x..`).
