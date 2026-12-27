# HIS gate review 430: spec/draft 31e27d27..dfb18728

Verdict: **FINDINGS**, one (F1). The cleared spec/draft head stays 31e27d27.

## Range
- 31e27d27 is an ancestor of origin/spec/draft dfb18728. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+6): analysis/r1.0-pr-checklist.md (a new section 5 item, owner emu).
- Saved in .work/clean-room/r430/.
- openg7250 reports ff, lint 0 of 609 and scan clean.

## Scans
- Diff token scan: no hits. Message scan: "CH394" and "HIS 40", both cleared HIS names.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Content
- **The new item.** In emu's T-B11-18 overrun case on 0cec9687, 21 packets were skipped and `rx_lost` rose by 20. The emulator's forced overrun signalled send-success for datagram 786 and then dropped it. The item stays open until a rerun shows `rx_lost` rising by exactly the packets skipped.
- Most of it is right:
  - It is not a firmware finding.
  - The image counts every refusal the chip signals, as HIS 40's rules ask: a SEND ended by INT_TIMEOUT counts as a lost datagram.
  - The emulator's fix (end such a send with a timeout) and the open condition (B11.7, Table M-6) are fine.

## Finding
- **F1. A hardware claim HIS 40 does not make.** The item says the real chip "does not do [this] after an accepted write ([HIS] HIS 40)". HIS 40 does not say that. It says:
  - INT_SEND_SUC is set when a SEND command completes (VERIFIED, datasheet).
  - But "**Not known:** whether Sn_CTRL reading 0x00 after SEND means the frame has left or only that the command was taken".
  - Its send rules are "the safe assumption, not a fact" (90-needs-hardware).

  So whether the real chip can still drop a frame after send-success is open. Citing HIS 40 for "it does not" turns an unknown into a fact, on the product side.

- **Fix.** Make the reason the test method, not the chip:
  - The forced overrun is meant to be a refusal the firmware can see. A drop after send-success is one no firmware can count, so the emulator's model was wrong for this test.
  - Whether the real chip ever drops a frame after INT_SEND_SUC is not known (HIS 40).
  - Suggested wording: "...the emulator's forced overrun signalled send-success for datagram 786 and then dropped it, a loss no firmware can see or count; a forced overrun must signal its refusal, which the image counts (HIS 40). Whether the real chip can drop a frame after send-success is not known ([HIS] HIS 40). The emulator is fixed to end such a send with a timeout (emu)."
  - The rest of the item can stay.

- **A note for emu, not a finding.** Ending the forced overrun with INT_TIMEOUT is an emulator choice. HIS 40 has INT_TIMEOUT for an ARP time-out, and it does not say what the chip signals when its send window is full. That is fine for the test, but no doc should present it as the chip's behaviour.

## Clean-room
No stock behaviour. F1 is an over-claim against HIS, not a leak.
