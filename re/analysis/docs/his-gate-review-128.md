# HIS gate review 128: tb/v1.1 ffde7ca1..3f315ac9

Date: 2026-12-15. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Range

The range starts at the cleared head tb ffde7ca1 (review 126), so there is no gap. It is one commit
with no merge, by on8st, and the start is an ancestor of the end. On origin, tb/v1.1 = 3f315ac9.

### tb 3f315ac9 (4 files, +78 -1)

Both rows had hit fault 10 RF_NOT_KEYED ("RF while not keyed"; Table A3-2, A3.9a item 6) on emu
ek35. That is a class-2 fault, which refuses arms until a reset (A3.5), so the next key was rightly
refused. The rows now avoid giving a forward reading while no RF is commanded.

- **T-A3-72.** The row feeds non-zero DUC I&Q from before the first key to after the last release,
  as a PTT SSB host does. It uses the existing t_m3_caps.Load at FEED_AMP, 0.05 of full scale,
  which is a tb test amplitude.
- **T-A3-13.** keyed_sensors sets the forward reading (10 W) only once TX_STATE bit 0 reports keyed.
  wait_keyed waits up to KEYED_WAIT_S, 0.5 s of radio time, a tb budget. If keyed never comes, the
  case is a part.
- Units for both: test_a3_13_standby and test_emu_a3_whole. openg7250 reports 1397 units OK.

## Checks

- Token scan (r67/scan.py): no hits.
- The fault, its class and its consequences are the product's own (Table A3-2, A3.5, A3.9a). No
  pin, register, stock sequence, timing or value, EEPROM calibration or crystal value appears.

## Verdict

CLEARED, no findings. The cleared head is now tb 3f315ac9. No findings are open.
