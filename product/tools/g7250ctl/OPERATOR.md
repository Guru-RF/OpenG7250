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
- Behind a firewall or on an emulator that passes only known ports, add
  `--local-port PORT` to every command.

## Everyday commands

| What | Command |
|---|---|
| Who is it, what runs, is a secret set | `g7250ctl info ADDR` |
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
  is and report the log.
- **"the radio kept its old address".** The new network setting did not come up (A1.6 C-4).
  Check `config get` and the log before you change the network again.

## Not a stop

- Status 32 with the first-secret hint: no secret is set yet. Set one in the window.
- Status 56 to `return-to-stock` or `vendor-recovery`: reserved in this firmware. The text
  names the way that works.
- Status 49 to a band limit at 50 MHz: 0 W there until P-PWR-2 (0079).
- A 55 to `rollback` with the other slot empty: nothing changed.
