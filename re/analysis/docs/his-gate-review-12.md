# HIS gate review 12 — his/next-tx 2ea70e7 (HIS 85 keying, HIS 80 transmit bits)

Scope: `git diff e836a26 2ea70e7 -- his` (emu worktree `.work/his-next-tx`,
local branch his/next-tx). It is one commit:
- `his/85-rf-control.md`: a new section, "Keying: the T/R sequence of the
  stock firmware", and two new open items;
- `his/80-rf-fpga.md`: one paragraph on the transmit status bits.

It was written to answer the product side's transmit-path questions 1 to 4.
The coordinator also asked about the leak-check flag on
`re/emu/images/manifest.yaml`, covered at the end.

## Clean-room form

There is no code, no function name, no address, no offset and no disassembly
in the text. The only numbers are pins, DAC channel numbers, shift-register
bits, and two stock values (see K1). On that front the commit is OK.

## Findings

The commit fails the core gate rule: **stock-firmware behaviour never
passes**. The section's own title and source line say that it describes the
stock firmware's behaviour. Its tags say "VERIFIED as the stock firmware's
behaviour". That is not a hardware fact made VERIFIED; it is a stock behaviour
made VERIFIED. Most of the hardware facts it uses are already in HIS 85 (the
T/R lines with their RX levels, chain A bit 7, the bias channels 2, 7 and 8,
PA10 and PB14 with their roles). What the section adds is mostly how the stock
firmware sequences them.

- **K1 — remove the stock behaviour.** These must not reach the product side:
  - the key order and the unkey order, as numbered steps;
  - "no delay separates the steps" and "each sequence runs in one pass";
  - the key sources beyond the hardware inputs PH6, PH3 and PH4: the
    Control's PTT and CW key, CAT and LAN PTT, VOX, the ATU tune carrier.
    These are stock features. The Control's key also runs over the
    stock interlink, which 0023 leaves idle;
  - the 10 ms arbiter that ORs the sources, and its arming after boot and
    after PH5 is seen high;
  - the CW and VOX hang times;
  - the 200 zero samples sent to the FPGA after keying;
  - the drive code clamp of 300 to 1000 (a value the stock firmware chose);
  - the "per-band scaling stage" in the stock transmit chain (stock software
    structure);
  - "PB14 is pulsed once at the DAC's start-up, never at a key";
  - "only the power-off path disables it (PA10)", and "the stock firmware never
    toggles it";
  - "at every key the stock firmware sends the configuration frame again";
  - "the bias settle time: the stock firmware allows none".

  The VERIFIED tags on all of these go with them.
- **K2 — restate what is hardware, per line, not per stock step.** List the
  lines by part, not in the stock order, and say that the order is a product
  design decision under the safety constraint in K4. Each line needs a
  function, its TX level, and a tag for the hardware fact. Where the only
  basis is that the stock firmware drives the line at a key, the tag is at
  most PROBABLE (basis: firmware analysis):
  - **T/R lines:** TX levels PF4 low, PC7 high, PF6 high, PH11 high. The RX
    levels are already VERIFIED in the table. The function of each line stays
    HYPOTHESIS. "One of PC7, PF6 or PH11 is the rear SEND output" is a good
    HYPOTHESIS with a radio check, and may stay.
  - **Chain A bit 7:** the T/R bit (already HIGH in the file). That bits 0 to
    6 come from the band selection stays as it is.
  - **Bias channels 2, 7 and 8:** set for transmit, 0 otherwise. The values
    are already left to calibration.
  - **Chain B preamp and attenuator** may be stated as a safety constraint:
    the receive front end off (preamp off, attenuator in) while transmitting.
    Tag PROBABLE, with the radio check.
  - **PA10 (chain A output enable, active low):** that disabling it drops all
    chain A outputs together, the T/R bit included, is fine as a hardware
    statement (HYPOTHESIS, from the shift register's kind), with its radio
    check. Say what the product must know: keep it enabled while chain A must
    hold the T/R bit. Leave out what the stock firmware does with it.
  - **PB14:** the DAC reset. The pin fact is already there; the start-up
    behaviour goes (K1).
- **K3 — HIS 80: keep only the FPGA interface fact.**
  - The configuration frame carries transmit status bits. That they are the
    FPGA's transmit enable is PROBABLE, and that they sit in byte 0 is
    PROBABLE.
  - If the FPGA has a transmit-buffer clear (the unkey step 5), state it as an
    interface fact, with its tag, without "at unkey".
  - Remove "at every key the stock firmware sends the configuration frame
    again".
  - Also remove the clause "since its key inputs are edge interrupts the
    emulator does not model", in HIS 80 and in the source line of HIS 85. It
    describes how the stock firmware takes PTT, which is a stock
    implementation detail. "The transmit side was not exercised" is enough.
- **K4 — answer the product questions without stock behaviour.** The radio
  checks are good and stay.
  - **Bias settle:** "not known" (HYPOTHESIS), with the scope check on the
    drain current and the bias voltage.
  - **Drive per band:** only "a radio measurement", with the dummy-load
    check.
  - **Safety constraint** (hardware basis: relays switched under RF): no RF
    drive to the FPGA until the T/R lines and chain A bit 7 are in their TX
    state and the relays have settled, and no switching back to RX while RF
    is applied. The relay settle time is not known, so give it a radio check
    (e.g. a contact-closure or forward-power trace against the line edges).
    This replaces "bias before the relay lines at key, removed before them at
    unkey", which is the stock order.
- **K5 — titles.** "Keying: the T/R sequence of the stock firmware" becomes
  something like "Keying: lines, levels and constraints". The commit title
  changes to match. The two new open items in "Not specified" are fine once
  they no longer refer to "the stock sequence".

Indirect leak check: even after K1, do not list the lines in the stock step
order, and do not keep any wording such as "first", "then" or "in this order"
that rebuilds it. Safety under 0023 and 0025: nothing here touches the
Control or the install path. The RX-only MUST rules stay unchanged. OK.

## The manifest flag (`re/emu/images/manifest.yaml`)

- The file is RE-side (`re/emu/`), not in `his/`, and the gate does not
  govern it. It is there by design: `re/emu/SECURITY.md` says the tracked
  manifest holds only load addresses and the provenance hashes of the public,
  encrypted vendor package. The decrypted-image hashes stay in the ignored
  `local.config`.
- On e836a26 the file holds exactly that:
  - the vendor zip, `.bbf` and `.ctl` names, hashes and sizes;
  - the load base, the application range, and the reset SP and PC;
  - empty `image_sha256` fields.

  It is no leak of image bytes, and it never reaches the product side (the
  product sessions read `his/` only).
- **What should happen:** keep the file, and give the leak check a narrow
  exception for exactly this path, with the reason "SECURITY.md: load
  addresses and provenance hashes only". Do not add a broad `re/` exclusion.
  Check that `image_sha256` stays empty (or that the check enforces it).
  The file must never be copied into `his/` or a product repo.
- I could not find the leak-check script in the tree on e836a26, so I have not
  read its rule. The exception goes wherever that check keeps its list.

## Verdict

**CHANGES** at 2ea70e7: K1 to K5. Not cleared for his/next. A diff check on
the revised commit is enough.
