# HIS gate review 550: tb/v1.1 c4fca002..550bfb90 (the TEST dl1 line beside T-B10-56 and -57, information)

Verdict: **CLEARED**, no findings. Cleared tb/v1.1 head: 550bfb90.

## Range
- c4fca002 (cleared in 549) is an ancestor of origin/tb/v1.1 550bfb90. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+118 -0): t_0142.py and unit/test_0142.py.
- Units: 2166 OK, run by the gate on a detached worktree at 550bfb90.
- Saved in .work/clean-room/r550/.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0. **Removed asserts:** none; nothing removed.
- The by_line names are "line 10" and "line 13". These are cleared HIS: DRDY on PE10 raises EXTI10 (80-rf-fpga.md), and the CH394 INT# is on PC13 (40-ethernet.md, VERIFIED).

## Content
`parse_dl1` reads the optional `TEST dl1:` console line of fw-m4's emu-ddc0 diagnostic builds:
- `k=v` tokens by name, bare tokens in the listed order;
- by_line_n and by_line_us as four values: neither, line 10 alone, line 13 alone, both.

After the unkeyed run of T-B10-56 and -57, `dl1_info` names shed_budget + shed_cap + shed_both + late + ring_dropped against rx_lost, with the difference:
- **with a dl1 line before the run:** both sides as differences over the run;
- **otherwise:** the last line's totals since power-on, against rx_lost at the run's end.

Which case applied is named, with the other fields and the line count. No line, or no console.log, is "not given".

Everything is an `information (not judged)` check with `True`. No judged point, pass or fail changes. Nothing is read from the image other than the console text it prints.

This gives the loss account I asked for (my (a) of 30 Dec) and the split of entries by cause.

## Clean-room
Test code on our own firmware's diagnostic output, run on the emulator. No stock behaviour.
