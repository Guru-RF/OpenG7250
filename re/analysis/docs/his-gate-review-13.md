# HIS gate review 13 — his/next-tx 0a520cd (PH6 PTT) and cb49c36 (HIS 40 against CH394DS1)

Scope: `git diff f79604b cb49c36 -- his` (emu worktree `.work/his-next-tx`,
local branch his/next-tx; base f79604b = origin/his/next, cleared at 4f058e5
by review 12). Four files, +33 −26:
- 0a520cd: `his/85-rf-control.md`, one bullet on PH6;
- cb49c36: `his/40-ethernet.md`, `his/90-needs-hardware.md`,
  `his/00-overview.md`.

Document checked against: CH394DS1 V1.2, the copy named in review 11
(SHA-256 49722bca…aa49, `.work/ch394/`, untracked).

## 0a520cd — HIS 85: PH6 active low with a pull-up

- Polarity is a wiring fact. Its only basis is the stock configuration, so
  PROBABLE is the right tag, and the radio check (the level at PH6 with the
  contact open and closed) is good. There is no stock sequence, timing or
  key source in the text. Clean-room form OK.
- **P1 — say whose pull-up it is.** "with a pull-up" does not say whether the
  pull-up is on the board or is the MCU's internal pull-up that the stock
  firmware enables. The second is a register value stock chose, and it is
  not a hardware fact. Write it the way HIS 40 handles INT# (F2-Q4):
  - PH6 is active low: PTT pressed pulls it low (PROBABLE).
  - Whether the board has a pull-up on PH6 is **not known**. The product
    must enable the MCU's internal pull-up unless one is found.
  - Radio check: the level at PH6 with the contact open and closed, plus a
    resistance check on PH6 to VDD with power off. Add it as a row in
    `90-needs-hardware.md`, like F2-Q4.

  Safety: nothing changes. The rule "RX-only firmware MUST NOT transmit on
  any change of these inputs" stays right below it.

**CHANGES** (P1).

## cb49c36 — HIS 40 against CH394DS1 V1.2

Every claim is checked in the paged text:

| Claim | CH394DS1 V1.2 | Result |
| --- | --- | --- |
| RST# low ≥ 1 µs; RST# high or reset command to access 12–19 ms (typ. 15); power-on to access 27–35 ms (typ. 30) | §10.4.3, table 10-6, p36 (tRSTTEMP0–3) | matches |
| SPI up to 62 MHz, mode 0 or 3 | features list, p2 | matches |
| MAC IEEE-assigned and burned in at the factory | §7.1.4, p11 (also p38, step 1) | matches |
| PHY_CFG at 0x002E: bit 7 reset (RST), bit 6 mode source (OPWD), bits 5–3 mode (OPMDC), bit 2 duplex (DUPS), bit 1 speed (SPDS), bit 0 link (LINKS) | table 6-1 p7; §7.1.15, table 7-6, pp13–14 | matches |
| UDP receive header: 8 bytes, IP 4, port 2, length 2, no destination | §12.2.4, p39 | matches |
| CH394DS1 never names the W5500 | no match in the text | matches |

- The tags are right. VERIFIED (datasheet) on the datasheet values, and the
  W5500 comparison is now marked as ours, at the evidence line and at the
  controller line. That settles the review 11 side remark.
- The HIS 90 rows are right: F2-Q1 is closed by the datasheet; F2-Q3 keeps
  the two-unit read; F2-Q5 keeps the radio test for a destination report
  elsewhere in the chip.
- HIS 00: the g7250-base note is a naming note only. OK.
- Nothing describes stock behaviour. The "firmware analysis" lines that were
  already there are not changed. Safety under 0023 and 0025: not touched.
- **E1 — name the variant the datasheet covers.** CH394DS1 states that it
  covers the **CH394Q** (SPI only). The CH394L (SPI and 8-bit parallel, 4
  sockets) is in CH394DS2, which was not checked (p1, p3; review 11). HIS
  does not say which variant is on the Main. Everything on SPI6 fits the
  CH394Q, but the VERIFIED datasheet values (the MAC, the reset timing, and
  PHY_CFG) hold for the CH394Q as written. Add one sentence at the
  evidence line:
  - CH394DS1 covers the CH394Q.
  - The variant on the Main is taken to be the CH394Q (PROBABLE: the
    chip is reached over SPI6 only, per the firmware analysis), and the package
    marking is the check.

  Add the marking read (board photo or a look at the chip) to the F2 rows in
  `90-needs-hardware.md`.

**CHANGES** (E1).

Nit, no change needed: "so each unit has its own" follows from an IEEE
assignment. The two-unit read stays the check, as written.

## Verdict

- 0a520cd: **CHANGES** (P1).
- cb49c36: **CHANGES** (E1).

Both are one-line wording fixes and a row in HIS 90. A diff check on the
revised commits is enough.

## P1 and E1 diff check — his/next-tx f940c0b and 13c95b3 (on cb49c36)

`git diff cb49c36 13c95b3 -- his`: `his/85-rf-control.md`,
`his/40-ethernet.md`, `his/90-needs-hardware.md` (+13 −9).

- **P1 done (f940c0b).**
  - PH6 is active low (PROBABLE).
  - A board pull-up is not known, so the product enables the MCU's internal
    pull-up unless one is found. That is the F2-Q4 form.
  - The stock configuration is no longer cited as the pull-up's source.
  - The two radio checks are there: the level with the contact open and
    closed, and the power-off resistance of PH6 to VDD.
  - HIS 90 has a matching row.
  - The RX-only MUST rule stays.
- **E1 done (13c95b3).**
  - At the evidence line, CH394DS1 covers the CH394Q only, and the CH394L is
    in CH394DS2.
  - The Main's variant is taken to be the CH394Q (PROBABLE, SPI6 only), with
    the package marking as the check.
  - HIS 90 names the marking check on the F2 rows.
- No stock behaviour is added, and the tags are right.

Nit, no change needed: the marking check also sits on F2-Q4 (the INT#
board pull-up), where it does not bear on the question. It is harmless.

**CLEARED** at 13c95b3 (0a520cd, cb49c36, f940c0b, 13c95b3) for his/next.
