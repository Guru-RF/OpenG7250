# HIS gate review 23 — clean-room check of fw/v2-m1 7852fbc4..ff7e8ac3

Asked by openg7250 on 2026-12-08. The question: does the range carry any
hardware fact beyond the cleared HIS at his/next 0fee9341, or any stock
behaviour?

- **The merges:** a7c1923e (fw/v2-m3 5757ae2) and 3f4508ed (fw/v2-m4
  15249aa2). Review 22 cleared their content. `git show --cc` is empty for
  both, so neither merge resolves anything of its own.
- **New:** 01f4876a (the store map's `[records]`) and ff7e8ac3
  (`g7250-first-install.bin`). Both have the on8st noreply address as author
  and committer.

## 01f4876a — store map `[records]`: CLEARED

- The secret record is kind 5, version 1, 32 bytes. The configuration record
  is kind 3, version 1, at most 256 bytes of Table M-3 TLVs: tag 1 address
  mode, tag 2 address, tags 3 and 4 netmask and gateway.
- "Empty" means the factory values of Table A1-4: DHCP, 0.0.0.0.
- These are our own store's format and the spec's tables, not a hardware fact
  and not stock behaviour.
- The store lives in our own application flash (HIS 15 rule 5). The change
  touches neither the EEPROM, nor the Backup SRAM, nor sector 0.
- Version and length become named constants, and nothing else in the
  firmware changes.

## ff7e8ac3 — `g7250-first-install.bin`: CLEARED

| Statement | Source | Result |
| --- | --- | --- |
| one flat file from 0x08020000 | HIS 15 "a flat image for 0x08020000" (factory image V1.0.1, VERIFIED extent) | in HIS |
| boot stage in sector 1, 0xFF up to 0x08040000, then slot A | our own layout (HIS 10, 0028 Decision 1); 0xFF is the erased-flash value (MCU) | ours |
| whether the vendor path takes this form is an F1 question; not proven on the radio | HIS 15 (entry condition and transport unknown; F1 is the gate) | matches HIS |

- The file adds no header, checksum, name or size rule of the factory image.
  It takes nothing from stock's file beyond what HIS 15 states, a flat image
  for 0x08020000, so it does not rebuild a stock format.
- It ends at the end of slot A, inside sectors 1–7. It never reaches sector 0
  (rule 1), and it stays clear of sector 6, the open staging question of HIS
  15 rule 5.
- `first-install` takes only a sealed boot stage and a sealed slot A image.
  The host test fixes the layout and the refusals.
- BUILD.txt says the file goes on no radio without ON8ST's go. That fits
  decision 0025 and HIS 90: F1 comes first.

Note for the radio day, no change needed: per HIS 15, the vendor path may
pass through the Control (candidate 1) and may check the image in ways not
known. A failed first install must still leave sector 0 intact. The file
cannot write sector 0, so the HIS 90 fallback (restore sectors 1–7 by SWD)
stays open.

## Verdict

**fw/v2-m1 7852fbc4..ff7e8ac3: CLEARED.** It has no hardware fact beyond HIS
0fee9341 and no stock behaviour.
