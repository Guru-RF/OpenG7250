# M5 skips of run fw-de0c2e0 (bench 9490a74): spec gap or bench limit

- Status: analysis, 2026-11-30. Changes nothing normative by itself. Input: the list of A1 skips
  of the last counted run, relayed by the openg7250 session (PLAN 25, "the remaining skips the
  bench can judge"). The fw plan itself was not read (it is not on `spec/draft`).
- For each emulator skip: does the spec leave the behaviour open (a gap), or does only the bench
  fail to observe it? Gaps get a proposal from 0104 on.
- Source: the spec at `spec/draft` fdee446; the test rows of Annex X3.

## Summary

| Test | Bench reason (relayed) | Verdict | Action |
|---|---|---|---|
| T-A1-04, T-A1-16 | a fixture call took over 10 s (time.advance 26 to 73 s); late erase in the first-secret window | bench limit: the window (A1.10), time over flash work (0073) and the late end (0081) are defined | none |
| T-A1-58 | F1 gate closed (P-SYS-5); runs only on the refmodel with `--f1` open | gap in the test row: it does not say that it needs the gate open, while Annex P says a foreign `UPDATE_BEGIN` gets 56 until F1 | editorial: name the gate in T-A1-58 |
| T-A1-64 | needs the sensor.set fixture | bench limit; the expected statuses are defined. Its wording changes with 0094 | none now; see 0094 |
| T-A1-86 | C-3-never-written store not built; two commit-word cuts not judged (no flash.log entry of the planned cut) | bench limit: "the first generation never holds a C-3 change" (A1.6 "C-3 at a start") defines the store; an emulator started on erased flash has one. The cut is the bench's own injection | none |
| T-A1-92 | cases whose places are "the firmware's choice" not run; "compact when the live sector is full" not judged (only the firmware knows the fill level) | gap: A1.6 leaves the encoding and places of numbers, commit words and records to the firmware, so a black-box bench cannot aim a fault at them, and no observable says why a compaction ran | 0104 |
| T-A1-96 | a set holding S2 and T3 is refused with 48 | the firmware is right under today's text: P-PWR-2 has no encoding, so its value "does not decode" (A1.12 item 1). The test asks for something no firmware can do yet | none new: 0095 (encoding) and 0094 (unit or board) settle it |
| T-A1-98 | no two renewals seen in dhcp.log | bench limit: renewal follows [RFC2131] T1 (A1.11); the bench needs a short lease | none |

Host-target tests (T-A1-54, -55, -59, -61, -63, -65, -67, -81, -99) are not emulator tests by design
and are not judged here.

## T-A1-58 — the F1 gate

Annex P P-SYS-5's placeholder: "no first install before F1; foreign `UPDATE_BEGIN` gets status
56". T-A1-58 asks that a synthetic stock image be installed through the streaming installer, on
the reference model. Both are right only if the test runs with the gate open. The row does not say
so. Editorial fix: "(reference model with the F1 gate simulated as open; with the gate closed, the
foreign `UPDATE_BEGIN` gets 56, Annex P P-SYS-5)".

## T-A1-92 — places and fill level

A1.6 "Store writes": numbers, commit words and records have "encoding and places the firmware's
choice". The test then asks for faults at those places (G-1's commit word unreadable in both
places; a fall-back whose C-3 record is unreadable). It also asks for a compaction "when the live
sector is full", which only the firmware can see. Black-box, the bench can neither aim the fault
nor tell why a compaction ran. 0104 proposes how to make the cases judgeable.

## T-A1-96 — S2 and T3

With no encoding for P-PWR-2, `SET_CALIBRATION` with S2 and T3 gets 48, as A1.12 item 1 asks.
Under 0094 (b), S2 and T3 are board values and the test reads "with a build holding S2 and T3";
under 0094 (a) the set holds them, with the encoding of 0095. Until ON8ST answers, this case stays
skipped, with the reason "needs 0094 and 0095".
