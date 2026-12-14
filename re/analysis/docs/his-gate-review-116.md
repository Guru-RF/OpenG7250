# HIS gate review 116: images 7b918c61-repro and 7b918c61-emu-keys

Date: 2026-12-14. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Scope

The two images are built by fw-m3 at 7b918c61, the fw/v2-m3 head cleared in review 115. They sit in
the shared g7250-fw .work/images folder, as 7b918c61-repro and 7b918c61-emu-keys.

fw/v2-m1 fast-forwarded 5a33f2a7..7b918c61. That brings no new commit, so the cleared m1 head is
now 7b918c61. On origin, fw/v2-m1 = 7b918c61.

Build logs: g7250-fw-m3 .work/logs/rgate-lit-imgp7b918c61.log (plain) and
rgate-lit-img7b918c61.log (plain plus emu-keys).

## Checks

| Check | 7b918c61-repro | 7b918c61-emu-keys |
|---|---|---|
| BUILD.txt revision | 7b918c6177 | 7b918c6177 |
| BUILD.txt repro | yes | yes |
| BUILD.txt build_prf3 | none (plain image; accepted as "none" since emu/bench 99c7e81c) | mode1 |
| BUILD.txt emu_keys_build | not applicable | true |
| `shasum -a 256 -c` | SHA256SUMS: 24 of 24 OK | EMU-SHA256SUMS: 8 of 8 OK |
| Hashes in a build log | 24 of 24 in both logs | 8 of 8 in rgate-lit-img7b918c61.log |

Both logs show "no test text" 17 times, "out/ holds exactly what SHA256SUMS lists" and
"rgate: ended DONE code 0".

The <folder>.BUILD.txt copies beside the two folders are missing. openg7250 has asked fw-m3 to add
them. They are not part of this check, which reads the BUILD.txt inside each folder.

## Verdict

CLEARED. Both images pass by id: 7b918c61-repro and 7b918c61-emu-keys. The cleared m1 head is now
7b918c61. No findings are open.
