# HIS gate review 30 — his/next-ch394send e9446270 (HIS 10 and 85, decisions 0129 and 0131)

Asked by openg7250-emu on 2026-12-10, for fw-m3's questions. The change is
e94462708781d48b75731c10f69a0566aa0558ea on his/next f5140969. It has one
commit, with the on8st noreply address as author and committer, and touches
only `his/10-reset-clock.md` (+12) and `his/85-rf-control.md` (+19). The
diff is in `.work/clean-room/r30/change.diff`.

Sources checked:
- RM0468 Rev 3, from the gate's copy `.work/st-ds/rm0468.txt`, which is the
  same file emu cites.
- The BU2506FV datasheet, `.work/bu2506/bu2506fv.txt` (ROHM, 2015).

## (a) HIS 85, RESET and the 0 words (decision 0131)

| Statement | Datasheet | Tag | Result |
| --- | --- | --- | --- |
| RESET low: every latch low, all outputs VrefL | "Power-on operation" p5 ("When RESET changes from H to L, all latch outputs turn into L"); pin table, pin 6 ("Fixes the output voltage to the lower reference level for all channels") | VERIFIED | right |
| Code 0 gives VrefL | as already in HIS 85 | VERIFIED | right |
| RESET does not clear the shift register | p5 ("although the shift registers are not reset") | VERIFIED | right |
| LD high loads the shift register into the addressed latch | "LD input" ("When LD=H, an internal shift register value is loaded into a latch"); pin table, pin 15 | VERIFIED | right |
| Whether a word latched while RESET is low reaches its output | pin table "fixes" against p5 "turn into L" | not known | right; the two texts do differ |
| The safe-state order gives VrefL in either case | follows from the rows above | — | right |
| VrefL is pin 1, VSS, the lower-reference input | pin table, pin 1 (one description for both parts) | HIGH, part MEDIUM | right; see W1 for what follows from it |
| "So the bias outputs sit at the board's VSS" | — | — | **W1** |
| VrefL on channels 2, 7 and 8 means no PA bias current | — | HIGH | **W1** |

### W1 — VrefL is pin 1's voltage, which is not known; "no bias current" is at most PROBABLE

- Pin 1 is the lower-reference input, not a ground pin. The datasheet lets
  VrefL be anywhere from 0 to 1.5 V (Electrical Characteristics, the VrefL
  row). The pin's name, VSS, says nothing about what the board ties it to.
  So "the bias outputs sit at the board's VSS" goes beyond the source.
  Write: "the bias outputs sit at VrefL, the voltage on pin 1; what the board
  ties pin 1 to is **not known** (0 V is likely, not checked)".
- "VrefL means no PA bias current" is tagged HIGH because "it is the value
  this spec makes the not-transmitting bias". That reason is circular: the
  spec choosing 0 as the safe value is not evidence about the PA. Whatever
  basis there is comes from the stock firmware writing 0 outside transmit,
  and the standing rule from review 12 caps a value whose basis is stock
  driving it at PROBABLE. It also depends on pin 1's voltage, which is not
  known (above).
- Write: "that VrefL on channels 2, 7 and 8 gives no PA bias current is
  PROBABLE (not measured; pin 1's board voltage not known)". Point to the
  bias radio check already in HIS 85 and HIS 90, which measures drain
  current and bias voltage. The MUST, bias 0 whenever not transmitting,
  stays as it is: it is the safe choice either way.

## (b) HIS 10, undefined space in a peripheral's block (decision 0129)

| Statement | RM0468 Rev 3 | Tag | Result |
| --- | --- | --- | --- |
| A reserved area gives a bus error; undefined space in a peripheral returns zeros | Table 7 note 1, p139 | VERIFIED | right |
| PWR is 0x58024800–0x58024BFF | Table 7, p134 | VERIFIED | right |
| PWR's registers end at offset 0x028 | Table 45, §6.8.10, **p294** | VERIFIED | right; page N3 |
| A read of 0x58024BFC returns 0 with no bus error | follows from note 1 and the two rows | VERIFIED | right; see question 3 |
| "and no side effect" | not stated | VERIFIED (with the rest) | N2 |
| The same on an H725 and an H735 | RM0468 covers H723/733, H725/735 and H730 (title) | HIGH | right |

## Nits

- **N1:** the emulator value. HIS is the hardware-facts interface, and
  0x4737454D is the emulator's own value. It is ours, not a leak, and it is
  marked as such. Still, it belongs in decision 0129 and `re/emu`, not in
  HIS. Keep the sentence as a pointer only: "the emulator answers differently
  there (decision 0129); that is the emulator's, not a hardware fact".
- **N2:** note 1 says undefined space "returns zeros". It does not speak of
  side effects. Drop "and no side effect", or tag it HIGH separately (a read
  of a location with no register behind it).
- **N3:** the PWR register map (Table 45) is on p294 alone. p295 begins the
  low-power D3 example. Write p294, not pp294–296.

## The questions asked

1. **The emulator value in HIS 10:** move it out, as in N1. A pointer to
   decision 0129 is enough.
2. **The two HIGHs in (a):**
   - "VrefL is pin 1" may stay HIGH. The pin table gives it plainly; only
     the part's identity is MEDIUM.
   - "No PA bias current" must come down to PROBABLE, as in W1.
3. **Offsets 0x02C–0x3FF:** yes. Table 7 gives PWR's boundary as
   0x58024800–0x58024BFF, so the offsets past the last register (0x028) are
   undefined space inside the peripheral. Note 1 covers them, and VERIFIED
   is right. The reserved offsets inside the map, such as 0x014 and 0x01C,
   are covered the same way.

**e9446270: finding W1 and nits N1 to N3.** Nothing in it is stock behaviour
except W1's basis, which the PROBABLE tag then states. Nothing in it is a
leak. With W1 fixed, a diff check is enough to clear it.

## Diff check of the fix, e9446270..a2409b1c

One commit, a2409b1c, with the on8st noreply address as author and committer.
It touches HIS 10, HIS 85 and the HIS 90 SPI2 DAC row. The diff is in
`.work/clean-room/r30/fix.diff`.

- **W1: fixed.**
  - The bias outputs sit at VrefL, pin 1's voltage. The 0 to 1.5 V range is
    VERIFIED from the datasheet's Electrical Characteristics. Pin 1's board
    tie is not known (0 V likely, not checked). "VrefL is pin 1" stays HIGH.
  - "No PA bias current at VrefL" is PROBABLE, with its basis stated (stock
    writes the bias channels 0 outside transmit). That is the review 12
    form, and it adds no stock sequence or value beyond our own MUST.
  - The bias-0 MUST stands.
- **New HIS 90 items:** the SPI2 DAC row adds two checks. One finds pin 1's
  connection and resistance to GND from photos, with power off. The other
  measures the PA stages' supply current with bias channels 2, 7 and 8 at 0,
  against the idle current. That runs in RX, with dummy loads on both ports,
  no drive, no PTT, under the step rule, and with our own image after F1.
  Nothing in it can key the PA or put RF on a port, so it is safe.
- **N1: fixed.** HIS 10 keeps only a pointer to decision 0129 and `re/emu`
  for the emulator's answer. The value is gone from HIS.
- **N2: fixed.** "No bus error" stays VERIFIED; "no side effect" is HIGH,
  tagged on its own.
- **N3: fixed.** Table 45, p294.

**his/next-ch394send f5140969..a2409b1c (e9446270, a2409b1c): CLEARED.**
