# HIS gate review 154: tb/v1.1 3cd8df5f..8f5335e1

Requested by openg7250 (15 Dec). Cleared tb head before: 3cd8df5f (review 153).
Gap check: one commit, 8f5335e1, on 3cd8df5f, no merge; 8f5335e1 is origin/tb/v1.1.

## Scope

t_cw T-A3-51 hang half:
- The window is now HANG_WINDOW_MS = 5600 (an unclamped 5000 ms hang delay measured on the emulator, ek43), up from 2500.
- `tx_ends` takes only rf.log's key 0 entries as the end of transmission, less the RF-off guard. It never takes a relay_word, tr or other entry.
- The check is split into "the dot ended" (cw.log store, else rf.log rf 0) and "the transmission ended within 5600 ms" (rf.log key 0).
- The row timeout is 60 s. The catalogue header moves to spec commit 107bd4ed, the same spec cleared in reviews 152 and 153. Units: A3_51HangEnd.

## Checks

1. Token scan over the diff and the commit message: no hit.
2. rf.log and its entry kinds (key, tr, relay_word) are cleared bench terms. relay_word is in emu/bench cefa4971 FIXTURES and was in tb before this range (t_emu_a3, t_m3_rfpath and others). The unit's relay_word value 16 is a test datum with no meaning assigned.
3. The 5000 ms figure is an emulator measurement of fw's own hang delay. It is not a stock-firmware value and not a hardware fact.
4. Safety (0023, 0025): the check is stricter, because only a real key 0 counts as the end, and a longer window measures rather than misses a late end. No new keying and no new target.

## Verdict

CLEARED, no findings. Cleared tb/v1.1 head: 8f5335e1.
