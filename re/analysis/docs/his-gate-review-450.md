# HIS gate review 450: spec/draft 6464601f..9834c375

Verdict: **CLEARED**, no findings.
Cleared spec/draft head: 9834c375.

## Range
- 6464601f is an ancestor of origin/spec/draft 9834c375. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+22): product-handover.md, "Status on 2026-12-27".
- Saved in .work/clean-room/r450/.
- openg7250 reports ff, lint 0 of 609 and scan clean.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Content
Each point checked against the gate's record. Every id named is on its branch on origin: 306f8e5d, 5886a726, ad40e16e, 0cec9687, cd323efe, 660a2a4e and dedd9601 on fw/v2-m1; a3714140, 5d506100 and c2232be0 on spec/draft; e7d50bef, eb91dab3 and 15f38fde on tb/v1.1; e164ca1f on ctl/mit-m4.
- **The session-end relay fault.**
  - Found by emu in the traces of the counted images 660a2a4e and dedd9601: chain A's T/R bit released 0.3 to 1.4 ms after RF off, with SEND asserted and PA10 low, the session end re-sending the relays' frame.
  - Fixed in 306f8e5d, and confirmed on cd323efe (i4) and 0cec9687 (j5, 440).
  - 660a2a4e and every image before 306f8e5d never key.
  - This matches unkey 399's record. The names used (chain A's T/R bit, SEND, PA10) are cleared spec terms (A3.6, Table A3-6b), and the fault described is our own firmware's.
- **j4.** 5886a726: RF gone counts from after RF off's writes return (426).
- **The keyed timeout from arrival.** e7d50bef and eb91dab3 (419, 425). The earlier late figures were the bench's delivery lag (417).
- **0153 (a).** Accepted, and implemented in spec a3714140 (with 5d506100), fw ad40e16e (441, 447), tb 15f38fde (446, 448) and ctl e164ca1f (442).
- **The keying stop and ON8ST's go** for the 0cec9687 release images (440, the reserved bench only), once today's count ends without new keying faults. This matches 443.

## Clean-room
Status text in cleared terms. No stock behaviour, no hardware fact beyond the cleared HIS.
