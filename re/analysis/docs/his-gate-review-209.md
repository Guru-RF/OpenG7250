# HIS gate review 209: his/next 4333c01a..f36227a6 (EXTI10 masked-line sentence)

Requested by openg7250-emu on 2026-12-21, for fw-m4's keyed 48 question through
the coordinator. Commit f36227a66eb715e62dda7172f69cc9a7fce5a074 is on the local
branch his/next-exti-mask in the emu worktree. Its parent is 4333c01a, which is
origin/his/next and the cleared HIS base (review 187).

## Range checks
- 4333c01a is an ancestor of f36227a6. The range has one commit and no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- One file changed: his/80-rf-fpga.md, 7 lines in and 1 out. Nothing outside his/
  changed, and his/90-needs-hardware.md (F4-Q7) is unchanged.
- Saved for the record: .work/clean-room/r209/his.diff and msgs.txt.

## Content
The commit adds one sentence after the §20.6.20 citation in the DRDY counting
paragraph. It is the wording the gate gave in its view earlier the same day.

| Statement | Source checked | Tag |
|---|---|---|
| An edge on EXTI10 while the line is masked in EXTI_CPUIMR1 sets no pending bit. | RM0468 Rev 3 §20.5, Table 144, p751: the "PRx bits of EXTI_CPUPR" column reads "No" for MRx = 0, and "Status latched" only for MRx = 1. | VERIFIED |
| So unmasking the line later gives no interrupt for that edge. | The text after Table 144, p751: "When the associated CPU interrupt is unmasked, the corresponding pending PRx bit in EXTI_CPUPR is set". | VERIFIED |
| MR10 = 0 means masked and 1 means unmasked. | §20.6.18, EXTI_CPUIMR1: the section starts on p764, and the bit text "0: Interrupt request from Line x is masked / 1: ... unmasked" (MR[21:0]) is at the top of p765. | VERIFIED |
| Under core masking (PRIMASK) the pending bit still latches, once. | The existing §20.6.20 sentence (one bit per line, set at the edge), with Table 144 for MRx = 1. | VERIFIED |

- **Traceability:** every statement cites the manual, by section, table and page.
- **Tags:** VERIFIED is justified, because each is an explicit statement in the
  manual. None of it was checked on a radio, and the text does not claim that.
- **Indirect leaks:** none. This is chip behaviour from the manual. It has no stock
  sequence, timing, chosen register value, data format, order or default.
- **Safety under 0023 and 0025:** the text describes behaviour and asks for no
  action on the radio. F4-Q7 and its step rule are unchanged.
- **Emulator:** the Renode note stays in re/emu, as asked.

## Scans
- Token scan of the diff: four lines hit the generic register and section names
  (EXTI_CPUPR1, EXTI_CPUIMR1, Table 144, PRIMASK). All of them are cleared HIS
  manual citations. None is a stock item.
- Commit-message scan: "his 80" and "EXTI" twice. These are the file's name and
  the peripheral's name. The message names no withheld stock item.

## Verdict
CLEARED, no findings.

O1 (nit, not blocking): "§20.6.18, p764" points to the start of the register
section. The MR bit polarity itself is printed on p765. "p764-765" would be exact.
The citation is traceable as it stands. The gate's own wording gave p764, so this
is the gate's slip, not the author's. The next HIS commit that touches this
paragraph can change it.
