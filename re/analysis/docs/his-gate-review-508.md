# HIS gate review 508: fw/v2-m4 73a8d45a..0b86cc4f (the fix for 73a8d45a's findings)

Verdict: **CLEARED**, no findings.
Cleared fw/v2-m4 head: 0b86cc4f.

## Range
- 73a8d45a (cleared in 483) is an ancestor of origin/fw/v2-m4 0b86cc4f. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- 11 files changed (+358 -93).
- Saved in .work/clean-room/r508/.

## Full line
Its own log shows 325 ok with none failing, 12 ==RUN== and 12 CLIPPY-OK, FULL-LINE-OK, no FAILED, `==COMMIT== 0b86cc4f`, and DONE code 0.

Flash A is 225036 and B 225068, as 73a8d45a.

## Scans
- Diff token scan: no hits. Message scan: "HIS-07" and "bias".
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: the `UnkeyRun::start` calls, changed only by the new settle-end argument (11 as stated).

## Product code
- **B10.5's underflow** (503, 70abc7dd): `DucFifo::key(now, iq, from)` starts the underflow at `from`. `KeyPath::underflow_from(now)` is `keyed_at`, or `now` where the settle is item 3's wait (the end of the one settle).
  - Before, it was RF enable, so without a relay move the unkey came underrun + 20 to 21 ms after the key, past B10.5's + 10 ms.
- **HIS-07, a give-up before RF** (75fc30f7, A3.9a item 4):
  - `KeyRun` keeps its settle end through `abandon()` (an `abandoned` flag; `pending()` is false once abandoned).
  - The board's give-up (main.rs's Err branch, and the emu-keys identity branch, which now calls `abandon()` instead of resetting `KEY_RUN`) passes it to `UnkeyRun::start(..., settled_us)`.
  - There, **only when RF was never on** (`!rf_was_on`), after RF off is tried, and only when `recommand_before_settled` is clear, the run waits until that settle end (a guard of `e - now`) before T/R, the bias and chain A go back.
  - Where RF was on, the normal RF-gone wait (`t_rf_off`, or the threshold) is unchanged. So no RF-gone wait is shortened.
  - So emu-keys and release run one give-up path (`give_up_key`, `BoardRf::unkey`, `UnkeyRun::start` with the settle end). That answers my point (1) of 28 Dec.
- **`stop_packet`'s `keyed_by`** now covers the relay wait and the key under way (`source.or(relay_wait).or(key_wait)`), so a stale stop releases a waiting key, as B11.6a needs.
- `KeyPath::still` folds the two `still` matches into one helper. The behaviour is unchanged (CWX's latched first press only where `latched`).

## Tests
In tests/keyed_timeout_b10_5.rs, three fail with 73a8d45a's behaviour put back:
- the underrun from the key without an RF-path change;
- T/R back only once settled with the flag clear, in the release case and the board-abandoned case;
- the stale stop releasing a waiting key.

One more holds the RF-path-change case. They run in emu-keys, emu-keys-ddc0 and the threshold-mode build. That answers my point (2).

On the emulator, tb's set variant `p_rf2_recommand` 0 (507) makes the image run the wait. The flag is read from the stored set's P-RF-2 byte 4.

## Also noted
emu's console-fix run on 73a8d45a shows no late DRDY service at the "net: load" prints. The 13-edge holds are gone, which confirms 483.

## For keying
0b86cc4f's set is the next candidate. 463's list applies, with T-B10-51 including its break-in-clear PTT case per 2ba134a1, and at `p_rf2_recommand` 0 judged (507), and T-B10-32 from the key to RF off (506).

## Clean-room
Our own firmware. No stock behaviour.
