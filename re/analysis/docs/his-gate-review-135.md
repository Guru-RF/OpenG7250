# HIS gate review 135: image 96080ad3-emu-keys

Date: 2026-12-15. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Scope

The image is built by fw-m3 at fw/v2-m3 96080ad3, in rgate job mxoc47s6. It is in the shared
g7250-fw .work/images folder as 96080ad3-emu-keys, with the note 96080ad3-emu-keys.BUILD.txt beside
it. The build log is g7250-fw-m3 .work/logs/rgate-lit-img96080ad3.log, which names mxoc47s6.

It holds the m3 commits after 7b918c61, each already cleared:

| Commit | What | Review |
|---|---|---|
| 92395a21 | The takeover entry goes to the READ_LOG log | 122 |
| 7fe8bdb4 | The TX-time limit counts from the key of A3.1a | 124 |
| 685de7c1 | The CW element observation word | 127 |
| 96080ad3 | 1029 is read with every 1027 check | 133 |

## Checks

| Check | Result |
|---|---|
| BUILD.txt (in the folder) | emu_keys_build true, build_prf3 mode1, revision 96080ad33a, repro yes |
| `shasum -a 256 -c EMU-SHA256SUMS` | 8 of 8 OK, which matches openg7250's own check |
| Hashes in the build log | 8 of 8 in rgate-lit-img96080ad3.log |
| Build log | "no test text" ×17, "out/ holds exactly what SHA256SUMS lists", "rgate: ended DONE code 0" |
| Note beside the folder | Commit 96080ad33aa1f3279c9f558d10c720f5225adb90, G7250_EMU_KEYS_IMAGE=1 build.sh --repro on m5cmini; agrees with the inner BUILD.txt |

## Verdict

CLEARED by id: 96080ad3-emu-keys. No findings are open.
