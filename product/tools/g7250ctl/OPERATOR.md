# g7250ctl: operator guide

One page for running g7250ctl against a G7250 with the OpenG7250 firmware. README.md has the
details, and the spec (product/spec) is the contract.

## Before you start

- Build it: `cargo build --release` in this folder. The binary is `target/release/g7250ctl`.
- Keep the radio's secret in a file, readable only by you (64 hex digits). Give it with
  `--secret-file FILE`, or in the environment variable `G7250_SECRET`. Never on the command
  line.
- Find the radio: `g7250ctl discover` (management port 7251). For a P2 view use
  `g7250ctl discover --p2`.
- Check the path to it: `g7250ctl net-check ADDR` (read only). The radio takes a P2 session
  only from its own subnet (B11.15). From behind a router you can find and identify it, but
  not open a session: put this host on the radio's link (a bridged link, not a routed one).
  net-check names the interface this host would use, the radio's netmask and where it came
  from, and whether the radio is on a link-local address (169.254.x.x). A link-local radio
  takes a session from any host on its link (0111); with a firmware from before 0111, give
  that interface a 169.254.x.x address too. Exit 0 means a session can be
  opened, 1 that it cannot, or that this cannot be told.
- Behind a firewall or on an emulator that passes only known ports, add
  `--local-port PORT` to every command.

## Everyday commands

| What | Command |
|---|---|
| First power-up of the open firmware: read-only pass/STOP list (never arms) | `g7250ctl check HOST` |
| Can this host open a P2 session with it (own subnet or behind a router; read-only) | `g7250ctl net-check ADDR` |
| Who is it, what runs, is a secret set | `g7250ctl info ADDR` |
| Bundle for a fault report: info, stats, config, calibration, caps, the whole log and check, with the time and version; read-only, no secret | `g7250ctl report HOST --tar` |
| Counters | `g7250ctl stats ADDR` |
| Log (add `--follow` to keep reading) | `g7250ctl logs ADDR` |
| Configuration | `g7250ctl config get ADDR`, `g7250ctl config set ADDR --secret-file F ...` |
| Capability record (read-only) | `g7250ctl caps ADDR` |
| First secret, after the first start or a factory reset | `g7250ctl set-secret ADDR --generate NEWFILE` |
| Change the secret | `g7250ctl change-secret ADDR --secret-file F --generate NEWFILE` |
| Restart | `g7250ctl restart ADDR --secret-file F --wait` |
| Firmware update | `g7250ctl install ADDR a.g7pk b.g7pk --secret-file F` |
| Update progress | `g7250ctl status ADDR` |

Add `--json` for machine-readable output. Errors go to stderr.

## Calibration and measurements (radio session only; CALIBRATION.md has the order of work)

| What | Command |
|---|---|
| Which TX parameters are set, which missing | `g7250ctl calibration status ADDR` |
| Keep the set (always before a change or a return to stock) | `g7250ctl calibration save ADDR --out FILE` |
| Set one parameter, keep the others | `g7250ctl calibration add ADDR --secret-file F --entry ID=HEX --source TEXT --backup FILE` |
| Put a saved set back | `g7250ctl calibration restore ADDR --secret-file F --from FILE --backup FILE2` |
| Sensor readings against your instruments | `g7250ctl measure sen HOST --out FILE.csv --ref NAME` |
| Supply words against the DMM (P-SEN-1 step 2.2) | `g7250ctl measure supply HOST --out FILE.csv` |
| The P-SEN-1 data file from the logged CSVs | `g7250ctl measure sen1-file HOST --meta FILE --supply FILE.csv --out-dir DIR` |
| Receive levels at known generator levels | `g7250ctl measure rxlevel HOST --out FILE.csv --f0 HZ` |
| Scope captures into the testbench's readings file | `g7250ctl capture --map FILE --test ID --scope 0=FILE.csv --out FILE` |
| Before a radio day: what the radio says and which protocols can start | `g7250ctl preflight HOST` |
| Check data files against the protocols' form (0.5) | `g7250ctl measure check FILE` |
| Pack a radio day's folder for spec (SHA256SUMS, summary) | `g7250ctl report day DIR` |
| The P-PWR-1 data file from the 6.2 sweeps | `g7250ctl measure pwr1-file HOST --meta FILE --sweep FILE.csv --out-dir DIR` |
| The P-RX-2 data file from the capture and both runs | `g7250ctl measure rx1-file HOST --meta FILE --params FILE --capture FILE.csv --run1 FILE --run2 FILE --out-dir DIR` |
| Receive check of a P-RX-2 candidate | `g7250ctl measure rx HOST --secret-file F --params FILE --f0 HZ --backup FILE` |
| Power sweep, dry run (keys nothing) | `g7250ctl measure pwr HOST --out FILE.csv --freq HZ --drive N` |

The P2 commands take the radio's host (no port). On an emulator add `--port-offset N`.
`measure pwr --key` transmits. Use it only under the radio session rules, into a dummy load,
with ON8ST's go. It is refused while the radio is not TX-calibrated.

## Exit codes

0 done; 1 the radio refused (the status and its meaning are printed); 2 bad command line;
3 no reply; 4 a reply that does not decode, or a local error; 5 not confirmed.

## Stop: do not go on, and do not repeat the command

Stop on any of the following. Read `g7250ctl info` and `g7250ctl logs` first, and ask before
you try again.

- **Exit 5 (not confirmed).** The request may have taken effect. Never send a write again
  blindly. During `install-stock` this can also be a pulled cable or a hung radio.
- **`install-stock` running.** It is one-way once the first sector is erased, and it erases the
  secret. Never interrupt it. It needs the stock image's SHA-256 and the owner's go.
- **`factory-reset`.** Network to DHCP and the secret is cleared. Until a new secret is set,
  anyone on the LAN can set one. Set yours right away with `set-secret`.
- **Status 33 (authentication failed) twice.** Wrong secret file. Don't loop: the radio counts
  failures (`mg_auth_failures` in `stats`).
- **Status 50 (refused while armed or transmitting), or "reset refused: RF present".** The
  radio is keyed or RF may be present. Unkey at the P2 host first.
- **"the new image rolled back".** The new image did not confirm itself. Don't install the
  same package again. Send the log lines from the trial to the firmware owner.
- **"update aborted; the radio needs a restart".** Do `g7250ctl restart` before anything else.
  RX does not work until then.
- **Log line `config: C-3 lost, TX closed until rewritten`.** TX stays closed. Write every C-3
  item in one `config set` (the 48 text names them), from known-good values only.
- **Log line `fault N entered (class 2)`, or a fault you don't know.** Leave the radio as it
  is and report the log: `g7250ctl report HOST --tar` collects it with the rest, and the
  `.tar` goes with the report.
- **"the radio kept its old address".** The new network setting did not come up (A1.6 C-4).
  Check `config get` and the log before you change the network again.
- **Exit 5 from `calibration restore`, or "restoring the saved set failed" from `measure rx`.**
  The set in force is not the saved one. Restore it by hand from the backup file (its last
  line is the command) before anything else.
- **`measure rx` ends in FAIL.** The candidate is not written to stay. Do not use `--keep`;
  report the per-rate lines.
- **TX_STATE shows keyed during `measure rx` or a dry run.** Something keyed that should not
  have. Stop the session and report it.

## Not a stop

- Status 32 with the first-secret hint: no secret is set yet. Set one in the window.
- Status 56 to `return-to-stock` or `vendor-recovery`: reserved in this firmware. The text
  names the way that works.
- Status 49 to a band limit at 50 MHz: 0 W there until P-PWR-2 (0079).
- A 55 to `rollback` with the other slot empty: nothing changed.
