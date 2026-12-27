# HIS gate review 444: emu/bench a01e4f21..b915a855

Verdict: **CLEARED**, no findings. The 430 note on TIMEOUT is taken up exactly.
Cleared emu/bench head: b915a855.

## Range
- a01e4f21 (cleared in 364) is an ancestor of origin/emu/bench b915a855. 15 commits, no merges.
- Author and committer are on8st <258096273+on8st@users.noreply.github.com> on every commit.
- 21 files changed (+1220 -57), every one under re/. Nothing in his/ or product/.
- Saved in .work/clean-room/r444/.

## Scans
- Diff token scan: emulator model and diagnostics terms on the RE side.
- Message scan: GPIO, PA10, PE10, TIM8, EXTI, `Sn_`, HIS 40, latch. These are RE-side commit messages on re/emu. They name cleared HIS facts and the emulator's own hooks, and nothing crosses to the product side.
- stock, V1.0.1, V2.0.1, factory: 0. No added line names a stock image, the vendor or the factory firmware.
- Host paths: none.
- Removed asserts: none.

## Content
- **None of the 15 is V2.0.1-driven,** so no stock-confirms run is due (20 Dec rule). They are diagnostics, a fixture's refusal signal, and a runner rule:
  - the runner's shifted-burst rule per boot and port (d6f51f5f);
  - duc.feed pause and ahead (ff3590dc);
  - the store hooks for the whole run (b1db2e03);
  - the IRQ probe frame and its smoke run (702f0eaf, 4aeecd68);
  - the agent ask timeout (147fde7f);
  - up to 8 watch ranges, read ranges, and LR with the last DRDY service in the watch (35713f8c, 32b26617, 916c1e7b);
  - T-A3-81's hp_last_taken note (9affec46);
  - the judged WFE wake (d5fc15a6);
  - PC hooks (3b7dee50);
  - the DRDY latch check (8aaa31f3);
  - the docs' counts (b915a855).
- **ab154404, the 430 note.** rx.overrun's SEND inside the window now ends with Sn_IR TIMEOUT (0x08), not SEND_OK (0x10), and sends nothing.
  - The model, FIXTURES.md and the check all say it is "this test method's chosen refusal signal, not the chip's behaviour".
  - The FIXTURES.md text says that HIS 40 gives that flag for an address-resolution time-out and says nothing on a full window. That is HIS 40 as it stands.
  - This is what 430 asked, and what the spec item cleared in 431 says.
- **Whole smoke at ab154404** (my5cq4yk, emu's hds16.out, `emu ab154404...` at its head, DONE code 0 after 1 h 28 min): every step ok except status_doc_check.
  - That step failed only on doc counts: the T-EMU count 91, the smoke steps 81, and M1-status's count.
  - b915a855 changes only EMU-JOB-STATUS.md and M1-status.md (+3 -3), so the smoke result carries to b915a855. emu reports status_doc_check 6 of 6 there.
- **The count on 0cec9687 runs on b915a855.** It is an emulator at a cleared head, so the 20 Dec rule (stock first on a V2.0.1-driven change) does not apply.

## Clean-room
RE-side emulator code. No stock behaviour reaches the product side.
