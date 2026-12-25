# HIS gate review 294: fw/v2-m4 6185106c..dbaae19c, and the image set 6185106c

Requested by openg7250 on 2026-12-25, in two parts:
- (A) two pushed commits on fw/v2-m4, product side (the firmware);
- (B) the image set built at 6185106c, with its measurement image. That head was cleared in
  review 287 and is on fw/v2-m1.

## (A) fw/v2-m4 6185106c..dbaae19c

### Range checks
- 6185106c, the cleared m4 head, is an ancestor of dbaae19c. origin/fw/v2-m4 is dbaae19c.
- There are two commits and no merges. Author and committer are on8st on both.
- 4 files changed, 237 lines in and 3 out: build.sh, layout/tests/forbidden.rs,
  radio/src/calset.rs, and a new file, radio/tests/armed_unkeyed_pass.rs.
- Saved for the record: .work/clean-room/r294/diff.txt and msgs.txt.

### Full line
Each commit has its own log in g7250-fw-m4 .work/logs, rgate-test-<id>.log, run at that commit.
Both logs show:
- FAILED 0 and FULL-LINE-OK 2;
- eleven ==RUN== and eleven CLIPPY-OK;
- "rgate: ended DONE code 0", and ==COMMIT== with the commit's own id;
- slot A and slot B both 227756 bytes (86.9 %), unchanged.

The "test result: ok" counts are 315 for 67799796 and 325 for dbaae19c. The rise matches
dbaae19c's new test crate.

### 67799796: B6 and 287 N1
- **The build_pwr2 line.** Each image folder's BUILD.txt now says whether its build holds a
  board P-PWR-2:
  - true in the three emulator keying folders (emu-keys, emu-keys-ddc0 and threshold mode);
  - false in the release, emu-ddc0 and measurement folders.

  build.sh checks the line in each folder with `grep -qx`, the same way it checks build_prf3.
  The emu-keys-ddc0 marker loop takes it as a fourth marker.

  The host test `build_pwr2_line` pins three things:
  - the three true lines and the three false lines;
  - the five per-folder checks;
  - that `values::BUILD_P_PWR_2` is present exactly when the emu-keys feature is on, and that
    it decodes (0095).

  The value of the line comes from the build's own calset. No stock value is involved. The
  images themselves are unchanged; only BUILD.txt changes, and with it the sums.
- **287 N1, the keyer timer's sync context.** The new build check
  `the_keyer_timer_s_sync_runs_only_in_thread_mode_below_tim7_n1_287` pins:
  - that `cw_timer::sync` has one caller, `BoardRf::cw_sync`;
  - that BoardRf is named only in p2.rs;
  - that `net::run` is spawned once, on the thread-mode spawner, and never on the safety
    executor;
  - that the safety executor spawns only tx_path, and tx_path's body names none of P2, BoardRf,
    cw_sync, `cw_timer::sync` or `net::`;
  - that TIM6_DAC, TIM7 and CEC are each a single call;
  - backstop.rs's priority layout: TIM6 0, TIM7 2, CEC 6.

  With that layout, TIM7 preempts both thread mode and the safety executor at the pend. That
  is the condition 2927adea's pend, DSB, ISB, then mirror read needs. 287 N1 is closed.

### dbaae19c: fix (4), tests only
- **The build check** `ddc0_first_and_the_1029_budget_do_not_test_the_arm_b10_7_item_2`:
  - it pins the bodies of `ddc0_first` and `keyed_beside_duc` as written;
  - it shows that 1029's budget in `read_hp_drained` gives 1029 nothing while a DDC0 packet
    waits, and tests none of ArmState, `tx.state()`, armed or `duc_header_only`.

  The arm changes only the length of the read, as spec 7a312051 asks for B10.7 item 2.
- **The host model** armed_unkeyed_pass.rs models that rule:
  - Its costs come from the emulator's timed-bus load lines in the dedd9601 rerun: about
    780 µs for a full 1029 read or a DDC0 packet, and 40 µs for a 1027 check. Those are bench
    measurements of our own image.
  - The 16 MHz is the image's own SPI6 clock (64 / 4, net.rs).
  - The two-datagram socket for 1029 is Table B2-2's row.
  - The ring is ddc::RING_SAMPLES.
  - At 48 and 96 kS/s: no DDC0 loss, 1027 within 10 ms, and nothing lost on 1029. The text
    says that last result is the model's figure, not a promise of item 2.
  - At 192 kS/s: DDC0 stays within its ring, and 1029 takes the slack while the CH394 drops
    the rest (gap_1029 only).

  T-B6-09's armed sub-run judges this on the emulator. The model does not stand in for it.

### Clean-room scan
- The diff scan hits only TIM6, TIM7 and CH394. These are cleared HIS names, used in the
  firmware's own context: its own priorities and its own socket use.
- The commit-message scan hits the same names. There are no hits for "stock", "V1.0.1",
  "V2.0.1" or "factory".
- Nothing in the range rests on stock behaviour. No register map or pin detail is added to the
  product side.

### Verdict (A)
CLEARED, no findings. 287 N1 is closed. The cleared fw/v2-m4 head becomes dbaae19c.

- **N1 (not blocking).** The new check proves the thread-mode context from the source's
  structure: who calls whom, who spawns what, and the priority table. It reads tx_path's own
  body, but not the functions tx_path calls. That holds today because P2 is owned by the net
  task and cannot reach tx_path's callees without being passed to them. If a later change
  shares P2 or BoardRf, for example through a static, the check would not see it. A debug
  assert in `cw_timer::sync` that IPSR is 0 would close this at run time. This is optional.

## (B) Image set 6185106c with the measurement image
I checked the copies in g7250-fw-m4 .work/images:
- **The sums files.** Each file in each folder matches its sums file:
  - 6185106c-repro: SHA256SUMS, 26 of 26;
  - emu-keys, emu-ddc0 and emu-keys-ddc0: EMU-SHA256SUMS, 8 of 8 each;
  - 6185106c-measurement: SHA256SUMS 7 of 7, and EMU-SHA256SUMS 8 of 8;
  - 6185106c-meas-release-check: 26 of 26.
- **The reported sums.** All 17 sums in the request match the files:
  - in repro: app-a.bin 4d4371b2..., app-b.bin 12c32ea0..., boot.bin 5dc5d679...,
    first-install.bin 754568a6..., slot-a.g7pk de381ee8..., slot-b.g7pk 7ebc1a25..., and the
    two duc-blocking test ELFs d31643e8... and 0a9b3424...;
  - emu-keys: merged 240b0c9c..., app-a 74c78cff..., app-b 7dcb6c65...;
  - emu-ddc0: merged 8394e175..., app-a 994599f8..., app-b f4f1938d...;
  - emu-keys-ddc0: merged 56805483..., app-a 118a9b5a..., app-b 728f6b05....
- **Revision.** Each BUILD.txt reads "revision: 6185106c04". There is no build_pwr2 line yet,
  as expected, because B6 came after this set.
- **The measurement job's release output.** Its SHA256SUMS equals the set's repro SHA256SUMS
  byte for byte.
- **The DTCM placement.** The build logs place p2::DUC (0x20000000, 30160 bytes) and rx::RING
  (0x20008e98, 14364 bytes) in DTCM. This holds in all eight ELFs: the release, emu-keys,
  emu-ddc0, emu-keys-ddc0 and measurement folders, slots A and B each.
- **The bus listing.** The listing's header for app-a emu-ddc0 is 0ae20148..., which equals
  the sha256 of the ELF in the set. The logs show the checker at "4 of 4 OK". I did not
  recount the 18 DSBs.
- **Sizes.** Release slot A is 227756 bytes (86.9 %). The measurement slot A is 233932 bytes
  (89.2 %).
- **Content.** The set is built from 6185106c, which reviews 286, 287 and 288 cleared. It adds
  nothing to the source.

### Verdict (B)
CLEARED, no findings. The image set 6185106c and its measurement image stand as reported.
