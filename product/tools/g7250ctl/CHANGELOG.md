# Changelog of g7250ctl

The host tool's own record of what changed, toward r1.0, its first release. The owner's view is
spec's release notes (`analysis/release-notes-r1.0-draft.md` on `spec/draft`); this file follows
them and names the commits. Decisions are spec's `decisions/NNNN`; sections are those of
`spec/network-interface.md`; protocols are those of `analysis/measurement-protocols.md`.

## Unreleased: ctl/main toward r1.0

- **Base:** spec 1.0 (tag `spec-v1.0`, 2026-11-21, decisions 0001-0066), with the decisions
  accepted after it, 0067-0083. The radio side it was checked against is fw/v2, up to 2626c4f.
- **Proposed decisions:** ctl/main holds no code that needs a proposed decision (0084-0112) to
  be in force. Where a command touches one, it says the decision is proposed, and works without
  it (section "Waiting on proposed decisions").
- **No key:** no command keys the radio outside the RUNBOOK's phase 6, and TX stays locked on
  every fw/v2 image (`NOT_CALIBRATED`; 0036).

### Management channel (A1.3-A1.10, Table A1-2)

- **Read commands:** `discover`, `info` and `stats` (550c210), then `logs`, `config get` and
  `calibration get` (f6c66f8).
  - The transport keeps the retransmission rules of A1.4 and 0069: the identical datagram, and
    at least 16 s for flash work (550c210).
  - `logs` reads pages and follows across a restart (f6c66f8).
  - The log ends on flag bit 1 (0074; 5f0f048).
- **Authenticated commands** (A1.10; b14233e):
  - one challenge per request, from the same socket;
  - a 33 is reported, never retried;
  - every write is read back, since replies are not authenticated;
  - the write session is ended with END_WRITE_SESSION.
- **Hints from statuses:**
  - 32 means no secret is set, and points to `set-secret` (0080; 957247d);
  - a 48 to a C-3 write names the lost state (0072; 37ed3c6), and a 48 with a region names
    the region (0039; 43ea58c);
  - a 33 after a stall names the restart (0081; cde9d0b);
  - a change to DHCP says the radio may move (0082; cde9d0b);
  - a status's text is looked up by its number, not by the Status enum (7a4f128).
- **A reply lost to a request that ends in a reset:**
  - It is resolved with IDENTIFY, never with UPDATE_ABORT (8ade0f8).
  - It counts as done only if the log names the request (c8f1471). Tag 11 tells for a factory
    reset (c8f1471), and a 32 to a retransmitted FACTORY_RESET is judged like a 33 (2a533a0).
  - Reset evidence is as A1.4 says it, and any restart ends the wait (bd0711f).
- **0074, the address change and the reset host:** an address change ends the write session; tags
  9 and 10 are "not known" while absent; abort with nothing to abort (5f0f048).
- **Update** (A1.8; 0043, 0067):
  - `install`, `status`, `abort`, `rollback` and package checks; status 64 (fae8466);
  - abort only a transfer in progress, and a changed running slot shows the reset (803cfc4);
  - a 55 on a block is a write failure, told apart from a restart (e0fee21);
  - "activated" only when the activation reply came (ca8bffb).
- **Return to stock** (A1.8a):
  - `return-to-stock`, `vendor-recovery` (reserved, 56) and `install-stock` (bb5fec9);
  - exit 5 when the switch is not confirmed, and `--resume` asks before the first erase
    (4d68735);
  - wording from the open-gate run (266bf29), and an abort before the first erase counts only
    when it answers 0 (092d134).
- **`--local-port`**, to send from a chosen local port through a firewall or an emulator
  (1421897).

### P2 host client (B2-B11)

- **The P2 client and the `p2` command:** session, set-up packets, the 100 ms keepalive, the arm,
  key edges and register writes (B5-B10; 07f750a).
  - The arm waits for the session, then for the TX_MODE_CLASS answer (ca8a875).
  - `Session::write_answered`; ATU_STATE and ANT_STATE in words (0124ef3).
- **`caps`:** the capability record dump (B4; 4fd0c31). Record fields at or beyond `cap_length`
  are absent, not asked (B4.8 rule 2; 643cb75).
- **Numbered High Priority packets** (B11.6a; 4e4dde0):
  - `--hp-unnumbered` to send without the numbering;
  - a PTT edge waits 30 ms past the arm and the last PTT (b4c0cce);
  - High Priority packets go at least 1 ms apart (B2.3 host note; 0054; c95577d).
- **Sequence numbers and words:**
  - General, DDC-specific and DUC-specific packets carry sequence number 0 (B2.7; c5036ad);
  - a DUC0 word at a TX range edge stays inside the range (B3.8; 9745027);
  - unfilled High Priority status fields show as such (B4.8 `status_fill`; 3c4b4f9).
- **`p2 rate`:** the read-only DDC0 receive check (T-B6-08; 8cef929). A rate STOP names the
  host's load (c497da7).
- **Against fw/v2, from fw's cross-check and re-review:**
  - No session over another host's (935a1f7).
  - A takeover is seen by fw/v2's notice (TX_ARM_STATE alone, drop reason 4) and confirmed by
    IDENTIFY tag 14 (36f7a04). The answer to the session's own TX_ARM is not a notice
    (0466df8).
  - A due keepalive goes out after a bounded drain of what is waiting (3189e65, fabcbb3).
    IDENTIFY goes on a socket of its own (fabcbb3).
  - `Session::start` clears the last session's registers (ddd5bac).
  - Telemetry is read by the record's `tlm_desc`, and a cell without its SENSOR_VALID bits is
    empty (B4.8, B9.5; 75993da). A tlm_count of 0 means SENSOR_VALID only (b79db24), and
    TLM_SWR 0 is not valid (d11bf21).
  - `p2 regs` shows what the radio does not have as absent (UNKNOWN_ADDRESS, `cap_length`;
    45396c2).
  - Calibration writes near a session's stop try a 57 again (70a6be4).

### Network path (B11.15)

- **`net-check ADDR`** (read only) says whether this host is in the radio's own subnet, and so can
  open a P2 session, or outside it (dd65207). The radio enforces that since fw/v2 2626c4f.
  - Outside, behind a router, it has discovery and identification only, and needs a bridged
    link.
  - It names the interface this host would use, and says whether the radio is link-local.

### Measurement tools (Annex P; the measurement protocols)

- **`measure sen`:** the P-SEN logger (0971947).
- **`measure supply` and `measure sen1-file`:** the P-SEN-1 data file (protocol 2; dfbf148).
  The exciter is not fitted (protocols O7; eb65acd). `--settle-ms` (61f05d8).
- **`measure rx`:** the T-B6-28 confirmation of a P-RX-2 candidate.
  - It started with e0c700f; the rate index comes from the rate (2631d20).
  - Forward power is logged while the frame is written (protocol 1.2-a; 8a01fb0).
  - It uses fw/v2's candidate route. The store is written only with `--keep`, after a pass
    (8dd5099).
  - A taken candidate is told by the stored id, read back (23be5e0).
- **`measure rx1-file`:** the P-RX-2 data file (protocol 1.3; 2509265).
- **`measure rxlevel`:** DDC0 data at known input levels (P-RX-2, P-SEN-5; 665d52a). An all-zero
  capture gives empty cells (4277956).
- **`measure pwr`:** the P-PWR-2 sweep.
  - A dry run and a gated key (86c9391).
  - A meter reading per step, with the band limit and fault stops (c962fa8).
  - The PA thermometer between keyed steps, with a stop above 60 °C (d3013d0).
  - A two-tone source (protocol 2.4; 172fce8), and each key's words kept (61f05d8).
  - It arms only with its session limits in force as asked; `--power-limit-mw` is at most
    100 000 (bb42818).
  - `--drive-cap`: no drive above the cap in force (spec a321d95; 0cbd3db).
- **`measure pwr1-file`:** the P-PWR-1 data file (protocol 6.2; 628b3c0).
- **`measure check`:** data files against the protocols' form (protocol 0.5; 37fb947).
- **Calibration set commands:** the TX calibration procedure and `calibration status`, `save`,
  `add` and `restore` (Table M-5; 0541aaf). They say that a P-SEN-1 or P-PWR-1 entry has no
  effect on fw/v2 yet (35dd73a).

### The first radio session

- **`check HOST`:** the read-only first power-up check, pass, note or STOP per step (92e1b1f).
- **`preflight HOST`:** what the radio says, and which protocols can start and why not
  (67c30c5). It names the closed FPGA bus gate (ebd32d2).
- **`report HOST`:** a read-only bundle for fault reports (dc0c819, 0205504). `report day` packs
  a radio day's folder as one archive for spec (a0c1d1e).
- **`capture`:** scope CSV exports into the testbench's readings file (62c65a5). A bus gives an
  event only when its value changes (8cd8438). tb's T-A3-27 dry run passed with it.
- **RUNBOOK.md:**
  - the first radio session, one page per phase (9f73f6c);
  - the radio day end to end (protocols 0.1, 0.2; 0161088);
  - one sequence with the testbench, and the drive cap (89757eb);
  - after spec's cross-check, with CALIBRATION.md (ca6ec21).
- **Command examples:** every command the RUNBOOK uses shows its example in `--help`, and the
  pages' command lines parse (9e013da).

### Security

- **The secret** comes from `--secret-file` or `G7250_SECRET`, never the command line. It is
  never printed. A generated one is written to a new 0600 file before it is sent (b14233e).
- **Keep the old secret file until the radio has restarted once since a change:** the store may
  fall back to the older generation at a start (0069 addendum; 63e6a1f).
- **Windows:** a generated secret file there gets a warning (bd0711f).
- **SECURITY.md** (e15e480):
  - a warning for a secret file others can read;
  - a test that no output path prints any part of a secret.

### Build and packaging

- `--version` names the commit it was built from (3126c35).
- DEPENDENCIES.md has the licence of every locked crate, kept in step by a test (4a0a05c).
- `scripts/package.sh` makes a reproducible release package for one checkout path (6ebad42,
  6596e5f). `scripts/mkimg.py` makes a synthetic image for the trial-boot path (8c1b582).
- `scripts/check.sh` runs:
  - the tests, both without and with `live-tests`;
  - `cargo doc` with `-D warnings` (f4ef5bd);
  - clippy for the five release targets (adca69d).
- `scripts/p2-relay.py` and `p2-capture-check.py` are for watching another P2 host (d3cb1c1).

### Tests

- **Live tests:** `tests/live.rs`, the P2 client against the reference model or the emulator
  (835924d, 346b869, dc51cf3, 9508f63).
- **Fuzz:** fixed-seed fuzzing of every decoder of radio input (00ce9f5). It now also covers:
  - a watchdog per case, so a hang fails;
  - a running session fed random datagrams;
  - the DDC0 analysis (1767531, 305e4f5).
- **Radio-day rehearsal:** against a fake bench. It found the 13 % power error and the section
  ids written as numbers (d97643c).
- **Flaky tests:** two fixed at their cause (f4476a4).

### Documents

- **OPERATOR.md:** the one-page operator guide (1e5136f, 55f5d53).
- **The other pages:** CALIBRATION.md (0541aaf), RUNBOOK.md (above), SECURITY.md (e15e480).
- **README.md:** the reference for every command.

## Waiting on proposed decisions

Each is proposed, not accepted. ctl/main works without it and says so where it matters.

- **0105, the measurement build** (`SET_MEASUREMENT_FLAG` 0x0070):
  - the RUNBOOK's keyed steps run only under it;
  - `measure pwr`'s drive cap follows its item 4: at most 25 at the first setting after a
    reset, 255 once the set holds P-PWR-1 (spec a321d95);
  - the 5-byte flag request is on `prep/0105` (25bc563), not on ctl/main.
- **0112, its bias:** a measurement build's bias comes from P-PWR-5, even in an incomplete set.
  `preflight` says it is not in force.
- **0095 and 0106, the encodings of Tables P-2 to P-4:**
  - the data files of `sen1-file`, `rx1-file`, `pwr1-file` and `rxlevel`, and the entries of
    `calibration add`, use them provisionally;
  - `measure check` checks the files against that form;
  - a stored entry has no effect on fw/v2 yet (35dd73a).
- **O6, P-SEN-5's sets** (a proposed amendment to 0106): `measure rxlevel` keeps sets by receive
  frequency range, `{start_hz, stop_hz, level_fs_cdbm}`.
- **0098, `GET_SENSORS_RAW`:** until it is in force, the P-SEN loggers take the raw words from the
  High Priority status (source `hp_status`).
- **0097, the same P-SEN-1 constants in the safety core and the host:** `sen1-file`'s check
  2.3-c names it. When the formula does not fit on a band, the protocol stops and the readings
  go to ON8ST.
- **0094 (b), board values:** they go into Table P-1 by a spec change. `measure check` and
  CALIBRATION.md wait on it for the board rows.
- **0111, the subnet while link-local:** `net-check` judges a link-local radio as fw/v2 does
  today, 169.254.0.0/16. With (a), every source on the link would be inside.

## Not run yet

- **The Linux interface listing of `net-check`** (`getifaddrs`) is compiled by clippy, but has
  not run: og7250's rgate hosts have no Linux lane. macOS ran it.
- **The live suite on an emulator instance with fw/v2** (backlog g) waits for an instance.
