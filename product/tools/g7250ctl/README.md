# g7250ctl

Command-line tool for managing the firmware of a G7250 running the new firmware (G7250-P2),
from the computer, without the controller and without AetherSDR.

- Status: **milestones M1 to M6**: `discover` (management broadcast and P2), `info`, `stats`;
  `logs`, `config get`, `calibration get`; the authenticated commands (secrets, `config set`,
  `restart`, `factory-reset`, `switch-level`, `clear-log`, `calibration set`/`clear`); the
  firmware update (`install`, `status`, `abort`, `rollback`, `package`); the return to stock
  (`return-to-stock`, `vendor-recovery`, `install-stock`); the P2 capability record (`caps`).
  Unit tests against a local socket; M1 to M6 were run against the reference model (M5 with
  the F1 gate closed).
- Protocol: the management protocol of `product/spec/spec/network-interface.md` part A
  (A1.1a, A1.3–A1.10, A1.8, A1.8a), UDP 7251. This tool is its reference implementation; any gap
  found while building it is fixed in the spec first (decision 0026).
- Tests: the host-side checks of T-A1-93 (decision 0070): `g7250ctl` drives every command of
  Table A1-2 against the reference model in `product/refmodel/` (decision 0019), and its own
  rules (request ids, retransmission, authentication, the update sequence, package checks) are
  tested there. The T-A1 tests themselves are tests of the radio; `g7250ctl` may be the host
  that runs them.
- Operators: OPERATOR.md is the one-page guide (how to run it, and which output means stop).
  RUNBOOK.md is the order of work for the first radio session, one page per phase (check, p2
  rate, measure sen, measure supply and sen1-file, measure rx, measure rxlevel, the power dry run, and keyed steps only under 0105).
  CALIBRATION.md is the TX calibration procedure: the order of work, the tool per parameter,
  the stored result and the way back (`calibration status`, `save`, `add`, `restore`).
  `tests/operator_guide.rs` checks that every command and option the three pages name exists.
- Dependencies: DEPENDENCIES.md lists every crate of `Cargo.lock` with its licence, each of them
  offering MIT or Apache-2.0; `tests/dependencies.rs` keeps it in step with the lock file.

## Build and test

```sh
cargo build --release     # target/release/g7250ctl
cargo test                # unit tests and the local-socket tests in tests/socket.rs
```

`scripts/check.sh` runs everything a review checks:
- the tests and clippy (`-D warnings`), each without and with `--features live-tests`;
- `cargo doc --no-deps` with `RUSTDOCFLAGS='-D warnings'`, public and private items, both ways.

Give extra cargo flags in `CARGO_FLAGS`, for example `CARGO_FLAGS=--offline scripts/check.sh`.
In doc comments, a citation in brackets that is not a link is escaped (`\[P2\]`). In the
comments that clap shows as `--help`, write it without brackets instead.

`scripts/package.sh` makes a release package for this host in `target/package/`, and publishes
nothing:
- `g7250ctl-<version>-<commit>-<host>.tar.gz` with the binary, README, OPERATOR, RUNBOOK,
  CALIBRATION and DEPENDENCIES, `LICENSE` (the MIT text), and under `licences/` the licence
  files of every crate linked in;
- `SHA256SUMS` for the binary and the tarball.

The name comes from `--version`. The script refuses a tree whose tool folder has uncommitted
changes, and refuses to run without the MIT text in `LICENSE`. The
tarball is reproducible: sorted names, owner 0:0, and the commit's time as every mtime.

Its own cargo workspace; the protocol crate is `../../firmware/crates/proto` (`g7250-proto`).
Static builds: `x86_64-unknown-linux-musl` and `aarch64-unknown-linux-musl`, Windows
`x86_64-pc-windows-msvc` with `-C target-feature=+crt-static`; on macOS the binary is
self-contained but links the system libraries (libSystem), as every macOS binary must.
`scripts/check.sh` compiles the tool for `x86_64-apple-darwin`, `aarch64-apple-darwin`,
`x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu` and `x86_64-pc-windows-msvc` (cargo
clippy with warnings as errors; no link, and no test runs there). It skips a target that is not
installed. The musl targets of the static builds are not installed yet.

## Transport (A1.4, 0069)

- A new request id for every request, increasing by one from a random start.
- No reply within 500 ms: the identical datagram is sent again (same id, payload and HMAC
  trailer), so the radio answers from its stored reply and does not execute it twice.
- An ordinary request is retransmitted 5 times. A request that may do flash work
  (`SET_CONFIG`, `SET_FIRST_SECRET`, `CHANGE_SECRET`, `FACTORY_RESET`, `SET_CALIBRATION`,
  `CLEAR_CALIBRATION`, `UPDATE_BEGIN`, `UPDATE_BLOCK`, `UPDATE_ACTIVATE`, `ROLLBACK`) keeps
  being retransmitted every 500 ms for at least 16 s (0069 item 4).
- Two sends of one client are at least 50 ms apart: the radio answers at most 20 requests per
  second per source, a P2 owner's included, and drops the rest (`mg_rate_drop`; A1.10, B11.14).
- After a status 34 (5 authentication failures from this host within 10 s) the tool sends that
  radio no authenticated request and no `GET_CHALLENGE` for 10 s, and says so on stderr: the
  radio answers 34 until 10 s pass without a failure (A1.10, 0135). Plain reads are not held.
- Only a reply from the address the request went to, with the same request id and command,
  is taken; of several copies the first is used.
- `--interval` and `--retries` change the timing for tests; the 16 s flash-work window stays.
- Requests go out from an ephemeral local UDP port. `--local-port <port>` sends from that
  port instead and reads the replies there, for every command. Use it behind a firewall, or
  on a network or emulator that passes only known ports. The tool refuses port 7250 for
  `caps` (B8.5) and port 1024 for `discover --p2` (B3.2). A port in use is an error that
  names it.

## Network path (B11.15)

`g7250ctl net-check ADDR` is read only. It uses P2 discovery (`--p2-port`, 1024), IDENTIFY and
GET_CONFIG.
- **The rule:** the radio takes C&C, DUC I&Q and register packets only from its own subnet,
  the address and netmask in use (fw/v2 since 2626c4f). Discovery and identification are
  answered from anywhere. A host behind a router finds the radio but cannot open a P2
  session; it needs a bridged link.
- **The radio's address:** the one it answers from.
- **The radio's netmask:**
  - static mode: GET_CONFIG C-1, when that is the address the radio answers from;
  - a link-local radio (169.254/16): every source on its link counts as inside (B11.15 under
    0111 (a), accepted). No router forwards to a link-local address, so reaching the radio
    shows this host is on its link. A firmware from before 0111 took only 169.254.0.0/16
    sources, so a host with a routable address gets a note to take a 169.254.x.x address if the
    session is refused;
  - DHCP: the radio does not report its lease's mask (Table M-3 has the static items only),
    so this host's interface mask stands in, and the output says so.
  - An unusable mask (a /31, a /32, non-contiguous) holds no source, as on the radio.
- **This host:** the source address its system picks toward the radio, and the interface
  that holds it (getifaddrs on Unix; not listed on Windows, where a DHCP radio's subnet then
  cannot be told).
  - The listing has run on macOS only. On Linux it is compiled (clippy) but has never run:
    og7250's rgate hosts have no Linux lane. Until it has, check a Linux result with `ip -4
    addr` on that host.
- **Notes:** masks that differ between radio and host, a static address the radio does not
  answer from, a link-local address taken without a complete probe (IDENTIFY tag 24), and
  the owner of a session in use (tag 14).
- **Exit codes:** 0 a P2 session can be opened; 1 it cannot, or it cannot be told; 3 no answer
  to either discovery or IDENTIFY.

## Secrets and authenticated commands (A1.10)

SECURITY.md has the short form: where the secret is read, the file modes, what is never shown,
and the test that checks it.

- The secret (32 bytes, 64 hex digits) comes from `--secret-file <file>` or the environment
  variable `G7250_SECRET`, never from the command line. The tool never prints or logs it. A
  secret file that others can read gets a warning (chmod 600 it).
- `set-secret --generate <file>` and `change-secret --generate <file>` write a new random
  secret to a new file (an existing file is never overwritten; mode 0600 on Unix) before
  sending it. On Windows the tool does not restrict the file: it takes the access rights of
  its folder, and the tool says so when it writes one. Keep secret files in your own profile
  folder, not in a shared one.
- `SET_FIRST_SECRET` carries the secret in the clear (spec A1.10, known risk): set it on a
  network you trust. `CHANGE_SECRET` sends it masked; afterwards the tool sends
  `END_WRITE_SESSION` signed with the new secret, which checks the change.
- Keep the old secret file until the radio has restarted once since the change. If the
  store falls back to the older generation at a start (spec A1.10 "The old secret in
  flash"; 0069 addendum), the radio is on the older secret again: the new one gets status
  33, and `logs` shows the fall-back line and `store: stale secret erased`.
- Every authenticated request gets its own `GET_CHALLENGE`, from the same socket (the radio
  keeps one challenge per address and port). A retransmission is the identical signed
  datagram. Status 33 is reported, never retried with a new challenge, because the request
  may have been executed.
- The write session belongs to this run's address and port, so every write ends it with
  `END_WRITE_SESSION`; `restart` and `factory-reset` end it by the reset. `end-session` is
  for a session left by another tool on the same address and port; otherwise the radio
  ends it after 60 s idle, and `restart` is accepted from any host in the meantime.
- Replies are not authenticated, so writes are read back: `config set` with `GET_CONFIG`,
  `calibration set`/`clear` with `GET_CALIBRATION`, `set-secret` with `IDENTIFY` (secret set).
- `config set` with a network change: the radio applies it after the reply (A1.6), so the
  read-back goes to the new static address, else to the old one (a fallback, C-4, is
  reported); after a change to DHCP use `discover`: from a static address the radio keeps it
  for at most 6 s while it asks for a lease, then takes the lease or a link-local address, so
  the read-back may still find it at the old address, and the tool says that it may move
  (A1.11; 0082). A change of address or netmask ends the
  write session and discards the challenges (A1.10; 0074): then no `END_WRITE_SESSION` is
  sent, and the next write takes a new challenge, as every write does. Without a certain
  change (same address and netmask read back) the session is ended as usual; with none held
  that is answered 0 and changes nothing.
- `config get` shows the SWR limit S2 and the PA temperature limit T3 as "not known" while
  the radio leaves tags 9 and 10 out (no S2 or T3 in the calibration set; Table M-3, 0074);
  `--json` gives null, never 0.
- Band limits are shown as the radio reports them: 0 W at 50 MHz until P-PWR-2 (a limit
  above 0 there gets 49; 0079), and 0 W on every band while C-3 is lost (log line
  `config: C-3 lost, TX closed until rewritten`; 0072). The tool checks no limit itself. A 48
  to a `config set` with a C-3 item names the lost state as a possible cause: it ends only
  with one `config set` of every C-3 item (max TX time, every band, S2 and T3). When the
  request also gives a region other than 0, the text names the region instead: only region 0
  exists in this version (A1.6 C-6; 0039).
- A 32 to an authenticated command means no secret is set (the tool always sends the HMAC;
  A1.10, 0080): the text points to `set-secret` in the first-secret window. In the installer
  the secret is kept in RAM, so a wrong secret there gets 33, as elsewhere. `stats` lists the
  counters the radio sends, `mg_auth_required` (0080) and `rx_lost` and `rx_late` (0130)
  included; it keeps no list of names.
- A 33 to a retransmitted request with flash work (other than those that end in a reset,
  which A1.4 covers) says that the radio may have restarted during the work. Flash work that
  never ends gets no reply and ends in a watchdog reset with the store as before (B2.3; 0081).
  The tool then points to `info` (reset cause) and `logs`. Flash work that ends late is
  answered with 55 when it ends; after the tool's 16 s that is a "no reply".
- `factory-reset` asks for confirmation unless `--yes`. `restart --wait` and
  `factory-reset --wait` wait until the radio answers with a lower uptime (30 s; 47 s after a
  factory reset, 0069).

## Firmware update (A1.8; Annex M "Package file")

- `install <addr> <package>…` checks every package file first (length, magic, header
  version, signature length, image SHA-256; 0071) and sends nothing if one fails. It reads
  the running slot (`IDENTIFY` tag 23) and sends the package linked for the other slot (or
  one for either slot); a release ships one per slot (0043).
- Block *n* is image bytes 512 *n* … 512 *n* + 511, each block its own authenticated
  request. Status 64 (store full, nothing taken): the same block is sent again as a new
  request; a second 64 in a row for one block ends the install. Status 53: sent again, at
  most twice.
- A failed `UPDATE_VERIFY` (55): every block is sent again, in order, with new request ids,
  and verified again (`--verify-retries`, default 1; 0067).
- Status 55 to a block is a write failure (A1.8 "Write failure"; 0043): the radio has
  discarded the transfer, so nothing is aborted; the tool ends the write session and reports
  that RX stays off until a restart (`restart`) or a new install.
- Another status that ends the transfer: the tool reads `UPDATE_STATUS`, and sends
  `UPDATE_ABORT` only if a transfer is in progress; the radio then stays in the update state
  until a restart (`abort --restart`, or `restart`). With no transfer, `IDENTIFY` decides: an
  uptime (tag 16) below the one read at the start shows that the radio restarted during the
  transfer (it answers the retransmitted block with 33, because its challenge did not survive
  the reset; RX runs again). Nothing is aborted, and the install is started again. If the radio stops
  answering, the transfer is left as it is: `install --resume` within 10 min continues from
  the blocks received (`UPDATE_STATUS`).
- `--resume` can compare only the block count, because `UPDATE_STATUS` gives no hash or
  version. A transfer of another package with the same number of blocks is therefore
  continued too, and then fails at the verify (55): every block is sent again, the verify
  fails again, and the transfer is aborted. Resume only the install that broke off.
- A request that ends in a reset (`RESTART`, `FACTORY_RESET`, `UPDATE_ACTIVATE`, `ROLLBACK`)
  loses its stored reply in the reset (Table A1-4). The host rule of A1.4 (0074): after a
  lost reply, retransmitting stops at the first 33, and the 33 or the silence is resolved with
  `IDENTIFY`, never with another request. The request counts as done only when the radio
  started after it (uptime, tag 16, below the time since the request or below the one read
  just before it) AND the last reset cause (tag 17) is software; for `UPDATE_ACTIVATE` and
  `ROLLBACK` the running slot (tag 23) must have changed as well; the version is never
  evidence. AND the log must say that it was this request: the last entry before the start
  entry is `restart: restart`, `restart: factory-reset`, `restart: update-activated ...` or
  `rollback commanded: ...`, and no `start: unexpected stop` follows the start entry (A1.7;
  0075, 0078). With the log lost at the reset, or not readable, the request is not confirmed
  and the tool says why; until P-SYS-9 is set that is the usual answer on a radio: check with
  `info` and `logs`. One exception: with the log lost, a `FACTORY_RESET` is confirmed when a
  secret was set before it and none is set after it (tag 11), and the tool says that this is
  the evidence used. A secret still set is never a confirmed factory reset. Otherwise the 33
  (or the silence) is reported with what `IDENTIFY` and the log showed (uptime, cause, slot;
  "cause unknown" when tag 17 is 0), the request is not sent again, and the operator decides.
  After a `FACTORY_RESET` the radio has no secret any more, so a retransmission gets 32
  instead of 33 (A1.4, 0080): both are judged the same way, to a retransmission only, and the
  tool stops retransmitting at the first of either. One limit: if another host sends the same request in the same window,
  its log line is the same, and the tool cannot tell that reset from its own. After an
  answered request the request ran: any restart ends the wait, and a cause other than software
  is named. Once verified, an install never sends `UPDATE_ABORT`.
- After `UPDATE_ACTIVATE` the tool waits for the reset and reads the result back: the new
  version runs in the target slot, as a trial, until it has confirmed itself (0044), or the
  rollback is reported. `--no-wait` skips this.
- `--downgrade` sets the downgrade flag for an older image (U-8). `rollback` starts the
  image in the other slot (0064) and waits the same way. A 55 to it means the other slot
  holds no good image (empty, bad, or erased by a begun update); nothing changes, and
  `info` shows the other slot. `package <file>` checks a file
  and shows its header without sending anything.

## Runs against the reference model

`tests/live.rs` checks the P2 client and the measurement tools against a live target: the
reference model, emu's instance, or a radio. The tests are `#[ignore]`, so a plain
`cargo test` never touches the network. Ask tb before a run against the model. The cases take
one lock, so two never run against the target at once, even without `--test-threads=1`.

```sh
G7250_LIVE_HOST=127.0.0.1 G7250_LIVE_OFFSET=14000 G7250_LIVE_LOCAL_PORT=23000 \
  cargo test --test live -- --ignored --test-threads=1
```

The offset is where port p sits (p + offset; tb's model on base 14000; emu's instance
32500; 0 for a radio). The local port must be in the target's host range (tb's model:
23000-23099; emu's instance: 40500-40599), and never 1024 or 7250. The checks:
- P2 discovery (board 200) and the capability record;
- reading registers without a session;
- a session: status every 50 ms, the record unasked, the token, `WATCHDOG_STATE` = 3. Each run
  prints its timeline (the first and last status packet after the run packet, the longest gap,
  and whether this host's stop or a takeover ended it), so a short count shows a late start or
  an early end. `check` gives the same timeline on its line when it STOPs on the count;
- `WATCHDOG_STATE` = 3 with no gap between the set-up packets and the run bit, five times
  (B5.1a);
- the arm rejected on an uncalibrated target (NOT_CALIBRATED or IN_FAULT);
- the power sweep dry run, with nothing keyed;
- `measure supply` from a points file: two rows of 20 status words each, in the protocol's
  columns;
- `preflight`: every part read, and the protocol list consistent with the record (keyed steps
  "not now" without `--rf-path`, waiting on step 3b; the supply step "can start" when its
  word is filled);
- B11.6a: stale copies of a High Priority packet are dropped (`hp_stale`), and the fifth in a
  row resynchronises (`hp_resync`);
- with `G7250_LIVE_SECRET_FILE` also: `measure rx`, which restores the calibration set.
- with `--features live-tests`, `G7250_LIVE_SECRET_FILE` and `G7250_LIVE_TX_CALSET` (a
  complete synthetic set from the target's owner): a key, then a stale copy of a keyed High
  Priority packet (PTT 1, old number), which must not key again (B11.6a). The feature exists
  for this test only. It works on loopback targets only, a release build refuses it, and the
  binary never uses it. The target's set is restored by its id afterwards.

Nothing keys.

`scripts/lossy-relay.py LISTEN TARGET SECONDS` sits between the tool and the model and drops
the first reply to every request once, so that retransmission is exercised (the model's
fixtures delay replies but lose none):

```sh
python3 scripts/lossy-relay.py 22251 21251 120 &
g7250ctl install 127.0.0.1:22251 a.g7pk b.g7pk --secret-file radio.secret
```

`scripts/mkimg.py [--out DIR] [--version M.m.b]` makes a synthetic application image, never
a real one, as two packages (`syn-img-a.g7pk`, `syn-img-b.g7pk`). The image holds a vector
table, the image header and a single `b .` loop. It passes the image check (A1.8, 0067) but
never confirms itself, so `install` ends in a watchdog reset and a rollback to the previous
slot (T-A1-68), and a `rollback` to it does the same (T-A1-84, T-A1-89). The layout comes from
product/firmware/docs/memory-layout.md ("Images") and crates/layout/src/header.rs, both at
b1b1abe. It was run on emu's instance for PLAN item 17.

### `bench`: one command per run, for tb (T-A1-93)

The bench's template, with `{port}` the model's management port and `{secret}` a file holding the
secret in hex:

```sh
g7250ctl bench {ip}:{port} --secret-file {secret} {args}
```

`{args}` is a Table A1-2 name (any case) with its options, or `update` with the package
file(s): `IDENTIFY`, `RESTART`, `SWITCH_LEVEL --payload 01`, `CHANGE_SECRET --new-secret-file
F2`, `update b.g7pk`. `--payload HEX` gives the request payload of Annex M. It is needed for
every command that carries one, except `READ_LOG` (from 0), `UPDATE_ACTIVATE` (permanent 0) and
`SET_FIRST_SECRET` (the `{secret}` file's secret). `CHANGE_SECRET` sends the new secret masked
(A1.10). Global options such as `--interval` and `--local-port` go before `bench`. Nothing
asks a question.

The last stdout line is one JSON object:
- `command`: the Table A1-2 name, or `update`.
- `status`: the reply's status, or `null` when no reply came. For `update` it is the status of
  `UPDATE_ACTIVATE`, or of the reply that ended the flow.
- `ids`: every request id the run used, in order. `requests` lists the same requests with their
  command, sends and status.
- `retransmits`: the total retransmissions.
- `reset_done`, for `RESTART`, `FACTORY_RESET`, `UPDATE_ACTIVATE`, `ROLLBACK` and `update`:
  - `{"how": "identify"}`: the reply came and `IDENTIFY` then showed the restart.
  - `{"how": "log"}`: the reply was lost, and `IDENTIFY` and the log showed that the request ran
    (A1.4 "Requests that end in a reset"; `status` is then `null`, and the 33 to the
    retransmission is in `requests`).
  - `null`: neither showed it.
- `refused`, for `update` only: `{"reason": WORD, "detail": TEXT}` when a package file was
  refused before `UPDATE_BEGIN`. WORD is one per check of Annex M "Package file", with nothing
  sent: `length`, `magic`, `header_version`, `signature_length`, `hash`; or `unreadable` (the
  file cannot be read), or `slot` (no package for the slot not running, after `IDENTIFY`).
- `error`: set when the run did not end with status 0.

Each authenticated request takes its own challenge. A write that may hold a write session is
followed by `END_WRITE_SESSION`, so the next run (another port) does not meet 35. The exit code
is the one below.

## Exit codes

| Code | Meaning |
|---|---|
| 0 | done, status 0 |
| 1 | the radio answered with another status (printed with its Table A1-3 meaning) |
| 2 | bad command line |
| 3 | no reply, or no radio found |
| 4 | a reply that does not decode, or a local error |
| 5 | not confirmed: the request was sent and may have taken effect, but the result could not be read back (`install-stock`: the activation reply was lost and the radio went silent, which is also what a pulled cable or a hung radio looks like) |

`--json` prints JSON on stdout for every command; errors go to stderr.
- AetherSDR's firmware page follows on the same protocol (`product/spec/spec/annex-aethersdr.md`,
  Q-O4).

## Language (decision 0037)

Rust, sharing the protocol crate with the firmware (not with the reference model); one static binary
for Linux, macOS and Windows.

## Planned commands

| Command | What it does | Spec |
|---|---|---|
| `discover [--wait s] [--broadcast addr]… [--p2]` | find G7250s on the local network: `IDENTIFY` to 255.255.255.255:7251 and any `--broadcast` address; `--p2` uses P2 discovery on port 1024 and lists any P2 radio, a radio with byte 23 set marked "TEST BUILD, not a release" (JSON `test_build`) (done, M1) | A1.5, B3.2 |
| `info <addr>` | model, MAC, firmware versions (running slot, other slot, boot stage), update state, owner, every tag of Table M-2 (done, M1) | A1.5 |
| `stats <addr>` | the `GET_STATS` counters, every name in reply order: the 48 of Table M-6 first (`rx_lost`, `rx_late` among them, 0130), then the firmware's own, which may change between versions and are not judged (done, M1) | A1.7, B11, Table M-6 |
| `caps <addr> [--raw]` | the P2 capability record: `CAP_REQUEST` to the register port 7250, read-only, starts no session (done, M6) | B4, B8.1 |
| `set-secret <addr> [--generate file]` | set the first management secret, in the window after the first start or a factory reset (done, M3) | A1.10 |
| `change-secret <addr> --new-secret-file f \| --generate f` | change the secret, masked (done, M3) | A1.10 |
| `end-session <addr>` | release the write session (done, M3) | A1.10 |
| `config set <addr> [items]` | change configuration items of Table M-3, read back (done, M3) | A1.6 |
| `calibration set <addr> --source s [--date d] --entry ID=HEX…`, `calibration clear <addr>` | replace or remove the calibration set, read back (done, M3) | A1.12 |
| `restart <addr> [--wait]`, `factory-reset <addr> [--yes] [--wait]` | commanded reset; factory reset of Table A1-4 (done, M3) | A1.9, A1.6a |
| `switch-level <addr> <1\|2>`, `clear-log <addr>` | (done, M3) | A1.6 C-2, A1.7 |
| `install <addr> <package>… [--downgrade] [--resume] [--no-wait]` | read the running slot (`IDENTIFY` tag 23), send the package linked for the other slot, verify, activate; watch the trial boot until it confirms itself (done, M4) | A1.8 (0043, 0067, 0071) |
| `status <addr>` | progress of an update or installation (done, M4) | A1.8 |
| `abort <addr> [--restart]` | abandon an update (not possible once a stock installation has started); with no update in progress the radio answers "restart needed 0" and nothing changes (0074) (done, M4) | A1.8, A1.8a item 3 |
| `rollback <addr> [--no-wait]` | return to the image in the other slot (done, M4) | A1.8 (0064) |
| `package <file>` | check a package file and show its header; sends nothing (done, M4) | Annex M "Package file" |
| `install-stock <addr> <image> --sha256 <hash> [--yes] [--resume] [--save-package file]` | return to the stock firmware: one-way streaming installation of an owner-supplied stock image (done, M5) | A1.8a items 3, 5 |
| `return-to-stock <addr>`, `vendor-recovery <addr>` | `RETURN_TO_STOCK`, `ENTER_VENDOR_RECOVERY`: reserved, always status 56 in this version; the tool says why and what to use instead (done, M5) | A1.8a items 2, 4 |
| `logs <addr> [--from seq] [--follow] [--poll s]` | read the log in pages to its end, the page with flag bit 1 ("more blocks follow") clear (0074); `--follow` keeps reading, across a restart of the radio (log kept: the sequence continues; log lost: from 0 again, 0068); a gap left by the ring is reported (done, M2) | A1.7 |
| `config get <addr>` | every configuration item of Table M-3 (done, M2) | A1.6 |
| `calibration get <addr>` | the calibration set: id, date, source, Table M-5 entries (values in hex until Table P-1 fixes their encodings) (done, M2) | A1.12 |

## P2 host client (part B, B5 to B10)

`src/p2/` is a level-1 P2 host client. The measurement tools of Annex P are built on it.
- `packets`: the C&C packets (General, DDC-specific, DUC-specific, High Priority), register
  packets both ways, and the High Priority status and DDC0 I&Q packets the radio sends.
- `regs`: the register map of Table B8-2 and the codes of Table B8-3.
- `session`: set-up, run, the 100 ms keepalive, receive by source port, register writes, the
  arm handshake, and stop.
  Its High Priority packets go out at least 1 ms apart (`HP_MIN_GAP`; B2.3 host note, 0054):
  port 1027 holds two and is read every 2 ms. A change asked for sooner waits, and goes out with
  the whole state in the next packet. `scripts/p2-capture-check.py` flags a host that sends three
  within 2 ms.

The client sets the PTT bit in one place only, `key_carrier`, and that takes a `KeyPermit`.
Only `KeyPermit::grant` builds a permit, and it needs three things: the command's explicit
key flag, record `tx` bit 4, and an accepted arm. A key is capped at 2 s. It ends with PTT
clear and PA enable clear on every path. Dropping a session unkeys it and sends a stop.
- `p2 regs <host> REG...` reads read-only registers without a session: it writes them, and
  the radio answers with the value in force (B8.4a, B8.5). It refuses any register that a
  write would change. `LINK_STATUS` reads "link down" at speed 0 and "below 100 Mbit/s" only
  for a real speed (B5.8); bit 17 is named.
- `p2 antenna <host> <connector>` (0099; Table B8-2) writes `ANT_SELECT` 0x0501 in a session
  of its own, then shows `ANT_STATE`.
  - Until P-ANT-1 is set (record `antennas` bit 8) the radio refuses it with `READ_ONLY` and
    value 0, and the tool says so. `KEYED` (an RF-path relay of A3.9) and `BAD_VALUE` (outside
    1 to `antennas` [7:0]) get their own text.
  - An RX-side setting (A3.6, B5.4): kept for the same host and at a takeover; another host's
    session starts from the default antenna of P-ANT-1.
- `p2 session <host> [--seconds S] [--rate KSPS] [--freq HZ] [--trace]` runs a receive-only
  session and shows what came in: the register pushes, the High Priority status and the DDC0
  packets, with the skips counted as unintended loss or planned skips and the unintended count
  beside `GET_STATS` `rx_lost` (below, "Unintended loss and planned skips"). It never arms.
- DDC0 sequence numbers (B11.7, spec 568d4f0). Consecutive numbers mean contiguous samples. A
  skip is a gap, never an error: the radio dropped those packets, for an overrun (High Priority
  status byte 30 bit 0 set) or for samples it discarded at a DDC0 retune or rate change (bit 0
  clear). `p2 session` counts the gaps, the numbers skipped in them, late or repeated packets,
  counter restarts and, apart from those, the status packets with bit 0 (overrun flags).
  "Numbers skipped" is packets lost only for an overrun: at a command the radio skips at least
  one number and need not count the samples lost around it (77683fe, T-B11-17); rxlevel's
  `packets_lost` column is that count. `measure rx` and `measure rxlevel` never join samples
  across a skip: a skip starts the capture block again, and a late or repeated packet is left
  out; both print the counts when any is not 0. A backward jump of more than 1024 numbers, or 4
  late packets each following the one before, is a counter restart (a new session or a radio
  reset, B2.7): the new number becomes the reference and the block starts again. Only bit 0 is
  called an overrun.
- Unintended loss and planned skips (B11.7, 0130). Each skip is judged by the High Priority
  status packets on either side of it: with byte 30 bit 0 set in one of them it is an
  unintended loss (its numbers are packets lost); with bit 0 clear before and after, a planned
  skip (a retune, a rate change, a key or an unkey). `p2 session` counts the two apart (and
  skips after the last status packet as not judged), reads `GET_STATS` `rx_lost` (Table M-6)
  before the start and after the stop, and prints the radio's rise beside its own unintended
  count: "agree", or "differ by N" (the radio also counts losses outside the numbers this host
  saw). It judges nothing. JSON: `ddc_unintended_lost`, `ddc_planned_skipped`,
  `rx_lost_before`, `rx_lost_after` and the gap counts. `measure rx` (also in its result file,
  as a `#` line) and `measure rxlevel` print the same line after their stop, from the session's
  own count of every DDC0 packet it took, not only those of the capture blocks.
- After a stop (B5.4, 0132): the radio may send stream packets for up to 100 ms after it
  receives the stop (DDC0, High Priority status, wideband, microphone). The stop reads the
  socket until 110 ms after it went out (10 ms on the way) and drops them without a word: no
  error, not handed on, not counted as lost. A stream packet read later is a radio fault: the
  first per stop is logged on stderr ("radio fault: a stream packet from port P came N ms
  after the stop"), the rest are counted. One still waiting at the next start is not the new
  session's. Register packets are not taken as stream packets: on port 7250 a push cannot be
  told from an answer, and A2.4's notices to an old owner come after a stop too.
- `p2 frontend <host> [--att DB] [--preamp on|off]` (0101; Table B7-2, Table B8-2) sets the
  receive front end in a session of its own, then shows `FRONTEND_STATE` 0x0601.
  - `--att` goes in High Priority byte 1443 (0-31 dB). Once P-RF-4 is set the radio applies
    the nearest attenuator step (the higher on a tie); before, it ignores the byte.
  - `--preamp` writes `RX_PREAMP` 0x0600. Group 6 is absent until P-RF-4, so before that the
    write is refused with `UNKNOWN_ADDRESS`, and the tool says why. `KEYED` gets its own text.
  - Both are RX-side settings, kept for this host and at a takeover; another host's session
    starts from the P-RF-5 default.
- `check <host>` is the read-only first power-up check of the open firmware on a radio. It runs
  the no-keying parts of `tests/live.rs` and prints one pass, note or STOP line each:
  - IDENTIFY (image, update state, owner);
  - P2 discovery, with the same MAC; with discovery byte 23 set, a note line "TEST BUILD, not
    a release (discovery byte 23 = N)": an emulator test build (Annex P), a measurement build
    or a beta, whose start lines in `READ_LOG` name which;
  - the capability record;
  - registers without a session (link, safety state, TX state); `LINK_STATUS` speed 0 reads
    "link down", any cause (a CH394 reset included), and "below 100 Mbit/s" only for a real
    speed under 100 (B5.8);
  - a 2 s receive session (status rate, the unasked record, the token, WATCHDOG_STATE);
  - the arm refusal.

  It never arms: the refusal is tried only while the record says TX is not calibrated. If a
  session of another host runs, it stops before the session steps. Exit 0 when there is no STOP.
- `report <host> [--out DIR] [--tar]` writes a bundle for a fault report to a new folder
  (default `g7250-report-<UTC time>`): `info`, `stats`, `config`, `calibration` (from `config
  get` and `calibration get`), `log` (`READ_LOG` from 0 to the end), each as `.txt` and
  `.json`; `caps` (`caps --raw`); `check.txt` (the `check` lines); and `report.txt` /
  `report.json` with g7250ctl's version, the start and end time and each section read or
  NOT READ with the reason. `--tar` also writes `DIR.tar`. It sends only read commands and
  `check`'s steps, and reads no secret. Exit 0 when the management port answered, 3 when
  not (the bundle is written either way).
- `p2 atu <host> <in|out>` (0100; Table B8-2) writes `ATU_MODE` 0x0402 (1 in line, 0 bypass) in
  a session of its own, then shows `ATU_STATE`.
  - Until P-ATU-1 is set the radio refuses it with `NOT_CALIBRATED` and value 0, and the tool
    says so. `KEYED` (also during a tune cycle) and `BAD_VALUE` get their own text.
  - In line uses the tuned state stored for the frequency in use, or bypass where none is
    stored (A3.9b item 7; 0103). A change sets `ATU_STATE` 0 or 1, and ends a 4 (failed).
  - Bypass at power-on and for another host; kept for the same host and at a takeover.
- `p2 rate <host> [--seconds S] [--rate KSPS]... [--tolerance PCT]` is the DDC0 receive check
  of T-B6-08, read-only. At each offered rate (from `ddc_rates`, or those given) it compares the
  packet rate with rate / 238 per second and counts gaps, losses, reorders and packets without
  238 samples, one pass or STOP line per rate. It stops at once when the record does not offer
  DDC0 (`streams` bit 0), as on today's emulator.
- The set-up packets go 50 ms before the run bit (`--setup-gap`), since [P2] orders nothing
  between ports. On emu's instance, a set-up sent with no gap sometimes left
  `WATCHDOG_STATE` at "written 0, effective 0" (PLAN item 17; reported to the firmware line).
- High Priority packets are numbered from 1, never 0, and restart at 1 with each session
  (B11.6a), so the radio engages numbered mode and drops stale or reordered copies.
  `--hp-unnumbered` sends 0 in every packet, as plain [P2] does.
- `--port-offset N` reaches radio port p at local port p + N, for an emulator that maps its
  ports at a fixed distance (emu's instance: 32500). Use `--local-port` for its host ranges.

## Raw sensor words (0098)

`sensors raw <addr>` asks `GET_SENSORS_RAW` (0x0063; Table A1-2, Table M-1) for the raw ADC word
of every sensor, with its read time.
- It needs no secret and no P2 session, and is read-only.
- A firmware without 0098 answers status 16, and the tool says so.
- The decoder (`src/sensors.rs`) follows Table M-1: the length is exactly 5 + 8n, and unknown
  kinds are shown by number.
- The command, the entry and the decoder are the protocol crate's (`Command::GetSensorsRaw`,
  `SensorRaw`, `decode_sensors_raw`; fw's, 0037).

## Measurement tools (Annex P)

### The raw-word logger of protocols 3 and 4 (0098)

`measure sensors-log HOST --out FILE --label STEP [--rate HZ] [--seconds S] [--append]` polls
`GET_SENSORS_RAW` and writes one CSV row per sensor per reply.
- Columns: `unix_time`, `t_ms` (since the run's start), `label`, `uptime_ms` (the reply's),
  `kind`, `index`, `raw`, `read_ms` (the entry's read time, ms of uptime), `bias_ch2`,
  `bias_ch7`, `bias_ch8`.
- The bias columns are filled on protocol 4 step 1 rows (`4.1-B`) only. They hold the stored
  set's P-PWR-5 codes, which a measurement build keys with (0112), read before the run starts,
  and are empty when the set has none. Check 6.1-b compares them with P-PWR-5's value (spec
  5f440ce2). A step 1 run whose set cannot be read writes nothing. `sen2-file` and `sen3-file`
  also take a log made before these columns.
- Read only, no secret, no P2 session: it runs beside a keyed sweep of `measure pwr`, for 3's
  temperature log and 4's forward words.
- Each poll is one send, waiting at most one period. A lost reply is counted, not retried, so
  the rate holds. 3.1 is 10 per second for 60 s; 4.3 is 600 s.
- The label names the protocol step (3.1, 3.3, `4.1-B` for `tx_band` B, 4.2, 4.3). The derivations of
  protocols 3 and 4 select rows by it, so one file may hold several steps.
- The file must not exist, unless `--append`: then the run's rows go after those in it. Its
  header must be the logger's, and the label must not be in it yet (the derivations take every
  row of a label). Both are checked before the first poll.
- A data file built from these words carries `"source": "get_sensors_raw"` (0.5). The session
  loggers of protocols 1, 2 and 6 keep `hp_status`.

### P-SEN-2: read rates, response and detection times (protocol 3)

`measure sen2-file HOST --meta meta.txt --log LOG.csv --sensors SENSORS.csv --out-dir DIR`
writes the P-SEN-2 data file. P-SEN-2 is a board value (0094 (b)): the tool prints its Table P-1
bytes for the spec change and writes nothing to the radio, and the file has no `encoded`.
- **Step 1** runs while the radio reads its sensors on its own clock: during a P2 session (a run
  bit, nothing keyed: `g7250ctl p2 session HOST --seconds 70` beside the logger) or with the
  measurement flag set (spec c7d7100). Otherwise the firmware reads on demand, and a poll would
  measure itself.
- **The read period** of each sensor `GET_SENSORS_RAW` lists, from the log's rows labelled 3.1
  (unkeyed, 10 polls a second, 60 s): the largest age of its word over the run, the reply's
  uptime less the entry's read time (spec 6c0e125). It approaches the period from below at 1 ms
  resolution, whatever the poll rate, so a 10 ms period is measured at 10 polls a second too.
- **The sensor file** (CSV, one row per sensor): `kind`, `index`, `step` (3.2, 3.3 or 3.4),
  `measured_us` (the scope rise time of 3.2 and 3.4, or the time constant of 3.3),
  `detection_ms` (the sensor's detection time as fw states it for the build, step 5),
  `reaction_us` and `processing_us` (Table A3-2's reaction time for the limit that uses the
  sensor, and the firmware's processing time), `raw_low` and `raw_high` (the sensor's
  plausible range of raw words, a board fact from the circuit and the ADC, HIS-11; low below
  high, 0137), `note`.
- **Response:** `measured_us` plus the read period. **Detection:** `detection_ms` as given.
  **Range:** `raw_low` and `raw_high` as given; each Table P-4 entry is 18 bytes (0137).
- **Checks:**
  - 3-a: each response within its reaction time less the processing time;
  - 3-b: each read period stable within 10 % (the largest age of each 30 s half against the
    whole run's), over a run of at least 59 s;
  - 3-c: each sensor's `raw_low` below its `raw_high`, and every raw word step 1 logged within
    its sensor's range (0137);
  - ctl's own:
    - 3-agree: where the period is longer than the poll interval, the median interval between
      changes of the read time agrees with it within 10 %;
    - 3-detection: each detection time at least its read period (step 5);
    - 3-sensors: a row for every listed sensor, with its range;
    - 3-rules: Table P-4, low below high included.

### P-RF-path: the unkeyed RF-path checks (protocol 0.7, 0123, 0125, 0127)

`measure rfpath HOST --step filter|settle|atu|send|record --rows ROWS.csv [--dry-run] ...` runs
protocol 0.7. It is step 3b of the RUNBOOK. Its values go into a measurement build (never a
release), so the record is a board value and nothing of it is written to the radio. The fields are
spec's (spec/draft b00262a7).
- **`RF_PATH_TEST`** (0x0071, 0125; measurement build only, authenticated): sets one test state,
  the chain A frame and the T/R state (0 receive, 1 transmit levels), with the PA DAC in reset.
  - The reply is the uptime (u64, µs) at which the outputs changed.
  - The state ends after 2 s unless renewed, on frame 0 with T/R 0, and on any session, fault,
    reset or other management request except `GET_CHALLENGE` and the reads (spec 92bc86df). So
    the tool renews it (challenge, then command) every second while it waits for you, and sends
    no `END_WRITE_SESSION`, which would end it.
  - Refusals: 57 in a P2 session, 50 armed or keyed, 58 updating, 48 under the measurement flag
    (or a T/R state not allowed), 17 for a wrong length.
  - The 5-byte form (0127): the frame, T/R 0, then the ATU latches PD13, PG2 and PG5. No safe
    latch value is restored, and a 5-byte command never ends the test state (spec c54361ab).
    After it, the radio refuses every arm until the next start, and DC power is removed before
    any keyed step.
  - The protocol crate has no `Command` for it yet, so it goes by its code.
- **`--step filter --secret-file F [--band N]...`** (check 1): each band, each bit 0-6, frame
  with that bit and T/R 0. You type the relay heard and the edge; each becomes a `0.7-1` row.
- **`--step settle --secret-file F`** (check 2): from check 1's confirmed bits, each change
  between adjacent confirmed bands whose bits differ (bands on one filter bit move no relay),
  then receive to transmit (chain A bit 7, T/R 1) and back, as
  a pair of commands. Enter switches; both uptimes are printed for the scope. You type the settle
  time; each becomes a `0.7-2` row.
- **`--step atu --secret-file F`** (step 5, 0127; after checks 1-3): a reference with all three
  latches at 0, whose changed relays (the power-on state) become the first `0.7-4` row, with
  latch `all` and bit null (spec 311fc288). Then, per latch and bit, that bit set alone and all three back to 0, so that each
  command changes one bit only. At each set you type the relay heard and, for PD13 bits 4-5, the
  antenna port (ANT1, ANT2 or none); each set becomes a `0.7-4` row. It says the power-off rule
  before and after.
- **`--step send --secret-file F`** (step 6, 0127): check 2's receive and transmit states on the
  first confirmed band, in the 2-byte form, while a passive probe watches the rear SEND contact.
  You type both levels (whole mV), whether a pull-up was used (true/false, with its resistor and
  voltage), and the T/R line SEND follows (PF4, PF6, PC7, PH11, or empty: null in the file); a
  `0.7-5` row.
- Every step always ends with the 2-byte frame 0, T/R 0. `--dry-run` prints the command sequence
  with each payload's bytes and sends nothing (no secret needed).
- **The rows** (`check,band_index,bit,relay_clicked,edge_hz,from,to,settle_us,latch,
  antenna_port,send_line,send_mv_rx,send_mv_tx,pull_up,note`; typed by hand too; a file of the
  first eight columns still serves checks 1-3):
  - `0.7-1` per bit tried (the relay that clicked, empty: none; the edge 3 dB below the passband
    level, empty: none);
  - `0.7-2` per change (`band N`, `rx` or `tx`; whole µs);
  - `0.7-4` per latch bit set, and `0.7-5` per SEND reading.
  The data file adds each band's `band_start_hz` and `band_stop_hz` from the record. A relay that
  did not click is `""`.
- **`--step record --meta meta.txt --check1-method receive_path|power_meter --out-dir DIR`:** the
  data file.
  - **0.7-1, one per band:** a bit is confirmed when a relay clicked for it and its edge is at or
    above the band's stop and below twice its start; of several, the lowest edge. A band with
    none is listed as not keyable (`chain_a_bit` null), which is not a fail; it fails only when no
    band is confirmed.
  - **0.7-2:** every change of step 2 was timed: each pair of adjacent confirmed bands, rx to
    tx, and tx to rx (spec 92bc86df). The verdict needs 0.7-2, 0.7-3 and a confirmed band.
  - **0.7-3:** `t_settle_us` = the longest × 1.1, rounded up; `t_rf_off_us` = 97 750 (0153) −
    `t_settle_us`, which must be above 0 (if not, stop and report).
  - **On a pass,** `encoded` is an object, `{"P-RF-2": hex, "P-RF-3": hex}`, in Table P-4's
    encodings (P-RF-2: `t_settle` u32 µs and re-command 0; P-RF-3: mode 1, `P_rf_off` 0,
    `t_rf_off` u32 µs). fw builds them in unchanged, with P-RF-1 from `chain_a_bit`. The file has
    no `source` (no raw words) and carries `check1_method`. `measure check` judges all of it.
  - **`0.7-4` and `0.7-5`** are readings only: hardware facts for the HIS (through the gate), not
    in `value` or `encoded`, and judged by no check. `pull_up` is a JSON boolean.
  - With `--dry-run`, the checks and the value are printed and no file is written.

### P-PWR-2: the limit values (protocol 5)

`measure pwr2-file HOST --meta meta.txt --rows limits.csv --out-dir DIR` writes the P-PWR-2 data
file. It is a board value (0094 (b)): on a pass it prints Table P-3's 60 bytes for the spec change,
and nothing is written to the radio (spec a4bceb42, e80c863a).
- **The keyed steps** run with `measure pwr --key --section 5` under the measurement build's
  caps, raised between sessions as in 6.2: CW, and `--signal two-tone` for the under-voltage
  IMD. Each step's readings are typed into the rows.
  - **The 50 MHz step** (0128 (a)): `measure pwr --key --measurement --section 5 --freq 50100000
    --rf-path FILE`. The record's 50 MHz entry is 0 W until P-PWR-2; under the flag it keys at the
    flag's cap (`--power-limit-mw`), and only with its TX filter bit confirmed in the passing
    P-RF-path file (0.7). The spectrum analyser reads the second harmonic at every step; the cap is
    raised only after the step below it was read.
  - **5-sen1** (spec 98b5fb00, 6670be7e): the step also needs `--psen1 FILE`, the passing P-SEN-1
    data file. With one set per band, each step's forward reading, converted with the file's
    50 MHz set, must be within 5 % of the wattmeter, else the sweep stops (the cap is not
    raised). With one set (n = 1) nothing is checked. When the stored set holds P-SEN-1, it must
    be the file's `encoded`, else the run is refused before anything is keyed.
- **The rows**, one per step: `field` (`s1_s2`, `p_min`, `temp`, `uv`, `p_ssb_mean`,
  `max_50mhz`), `run` (1, or 2 for 5-b), `band_index`, `freq_hz`, `supply_mv`, `drive`, `fwd_mw`,
  `pep_mw`, `swr_meter`, `swr_radio`, `harmonic2_dbc`, `imd_dbc`, `tc_mc`, `note`. Optional:
  `sensor_raw` with `source`, and `sensor_mc` once P-SEN-6 is set. A **chosen** field (`s1`,
  `s2`, `t1_mc` to `t4_mc` before the offset, `temperature_hysteresis_mc`, `p_swr_mw`,
  `p_temp_mw`, `overvoltage_mv`) is a row with `chosen` true, `value` and `rating_source` (the
  HIS-12 rating or [G7250-MAN]). So the value derives from the file alone.
- **The value**, from run 1:
  - `p_min_mw` = 2 x the highest, over the bands, of each band's lowest power with the radio's
    SWR within 10 % of 2.0;
  - `REDUCE` = the highest supply where CW power is 1 dB under its 13.8 V reading, + 0.3 V;
  - `UNKEY` = the highest supply where the harmonic (CW) or the IMD (two-tone) is 6 dB over its
    13.8 V reading, + 0.3 V;
  - per band, then the higher over the bands;
  - T1-T4 = each rating less the largest thermocouple-minus-sensor offset and 5 °C;
  - `P_ssb_mean` = the mean of `fwd_mw` x 100 000 / `pep_mw`;
  - the 50 MHz maximum: fit power = a x drive^b over the rows at or below a quarter of the
    highest drive (three or more). In drive order, take the first row where the harmonic reaches
    -43 dBc or the power is 1 dB under the fit, less 10 %; if none, the highest power less 10 %.
- **Checks:**
  - 5-a: Table P-3's order rules, with `UNKEY` at least 0.5 V below `REDUCE`. It fails if not,
    and `UNKEY` is never moved;
  - 5-b: run 2 within 5 % (voltages 100 mV), open with no run 2;
  - 5-c: the 50 MHz maximum above 0, stating the AM field of 0087's entry;
  - 5-swr: the radio's SWR within 10 % of the meter's;
  - 5-temp: open until P-SEN-6, so no file passes, and no bytes follow, before it is set (O4);
  - 5-chosen: every chosen field once.

### P-PWR-5: the PA bias (protocol 6.1)

`measure pwr5-file HOST --meta meta.txt --rows bias.csv [--psen3 P-SEN-3.json] --out-dir DIR`
writes the P-PWR-5 data file (kind unit; spec a4bceb42, 5f440ce2).
- **The rows**, one per step, typed from the bench: `run` (1, or 2 after a power cycle),
  `channel` (2, 7, 8), `code`, `supply_current_ma` (the bench supply's readout or the DMM),
  `target_ma` (per channel, from HIS-12), `keyed` (true), `note`. Optionally `raw_current` with
  `source`: the radio's word, which is information only, since P-SEN-6 converts it only once
  set. The file has a `source` only then.
- The codes are raised one channel at a time (2, then 7, then 8; the others at their found codes
  or 0) and written between keyed steps with `calibration add` (0112). Per channel, the rise is
  the current over that channel's row at code 0. The value is the last code whose rise is at or
  below the target.
- **Checks:**
  - 6.1-a: per channel, the rise within 10 % of the target;
  - 6.1-b: every used step 1 row of the P-SEN-3 file was logged with the same three codes. Without
    `--psen3`, or with other codes, it stays open. The radio day runs 6.1 before protocol 4, so
    write this file again after it;
  - 6.1-c: per channel, run 2 at the found code within 10 % of run 1.
- On a pass, `encoded` is the 3 x u16, and it prints the `calibration add` line.

### P-SEN-3: RF while not keyed (protocol 4)

`measure sen3-file HOST --meta meta.txt --log LOG.csv --leakage L.csv --unkeys U.csv --psen1
P-SEN-1.json --psen2 P-SEN-2.json [--p-rf-off-mw MW] --kind unit|board --out-dir DIR` writes the
P-SEN-3 data file.
- **The log** (`measure sensors-log`), forward words (kind 0, index 0) under three labels:
  - `4.1-B`: step 1 on `tx_band` B, keyed with all-zero DUC samples, at least 20 words;
  - `4.2`: unkeyed, the noise of step 2;
  - `4.3`: 600 s unkeyed, for check 4-c.
- **The leakage file:** per band `band_index`, `freq_Hz`, `leakage_dBm` (at the load: the
  attenuator added back), `note`. The data file adds `raw_fwd_mean` and `raw_fwd_sd` per band.
- **The unkey file:** per unkey `t_send_release_us`, `t_below_threshold_us`, `note`.
- **The P-SEN-1 and P-SEN-2 data files** must have passed. They give the forward law (N and each
  set's c1, c2), which brings raw words to mW, and the forward read period.
- **Threshold:** the larger of 4 x the highest leakage and the unkeyed noise (mean + 5 sd,
  through the law; with several sets, the one that gives the most power). The file says which
  governs, rounded up to whole mW.
- **`t_blank`:** the longest fall below the threshold after SEND released, plus two read
  periods, rounded up to 1 ms. **The shortest CW element gap** is `t_blank` plus two read
  periods. It is stated for hosts, not a further condition (Table P-1; spec e9cf198), so no check
  judges it.
- **Checks:**
  - 4-a: the threshold at or below `P_rf_off` (`--p-rf-off-mw`). Without it the check stays
    open, which is not a pass, so no P-SEN-3 file passes before P-RF-3 is set;
  - 4-b: `t_blank` below `t_reset_wait` (2 s);
  - 4-c: no word of the 600 s above the threshold;
  - 4-bands (a named check since spec 98b5fb00): a reading and 20 words on every `tx_band` entry
    with a maximum above 0 W; a 0 W entry (50 MHz until P-PWR-2) is named, not keyed, not
    missing. ctl's own: 4-psen1, 4-psen2,
    4-threshold, 4-unkeys.
- `--kind unit` writes `encoded` and prints the `calibration add` line. `--kind board` prints the
  Table P-1 bytes for the spec change, and writes nothing to the radio.

**Step 5, the RF-gone decay (0116; spec a4bceb42):** `measure rf3-file HOST --meta meta.txt
--decays D.csv --rf-path 3b/P-RF-path.json|--t-settle-us US --psen3 P-SEN-3.json|--p-rf-off-mw MW
--out-dir DIR` writes P-RF-3 in mode 0, its own data file (kind board).
- **The decays file:** one row per unkey from step 3's scope traces, at the band maximum on each
  band: `band_index`, `freq_hz`, `power_mw`, `t_unkey_us`, `t_below_p_rf_off_us` (µs from the
  trigger), `note`. Every row is used.
- **`P_rf_off`:** the passed P-SEN-3 file's threshold (the lowest 0119 allows; ON8ST's choice,
  O5), or `--p-rf-off-mw` only if a later decision sets another.
- **`t_rf_off_us`:** the longest decay + 10 %, rounded up. **Check 4-d:** it plus the `t_settle_us`
  in force (the 0.7 file's, or `--t-settle-us` for a stored P-RF-2) is at most 97 750 (B10.5; 0153).
- The value is `{"mode": 0, "p_rf_off_mw", "t_rf_off_us"}`. No `source`, since the file reads
  no raw words. On a pass it prints Table P-4's 9 bytes for the spec change; nothing is written
  to the radio. It only feeds a later mode-0 P-RF-3: the measurement build stays in mode 1
  (0.7).

Every command that runs a P2 session first reads IDENTIFY (tag 14, the owner) over its own
socket. It refuses to start while another host's session runs, since on fw/v2 any C&C packet
from another IP:port takes the session over. A target with no management answer gets a note.
If the session is taken over anyway, the command stops with that error and sends nothing more,
not even its stop: any packet would take the session back. fw/v2's notice to the old owner is a
register packet holding TX_ARM_STATE alone, with drop reason 4 (TAKEOVER), sent in three copies.
Its value need not change (the generation moves only on an arm, and `last_drop` stays 4 after
the first takeover since a reset), so the notice itself is the candidate. IDENTIFY confirms it:
an owner that is not this session's socket, or no answer, is a takeover. A notice IDENTIFY does
not confirm is not asked again for a second, which covers its copies. The answer to the
session's own TX_ARM write has the same shape (TX_ARM_STATE alone), so for one second after that
write a lone TX_ARM_STATE is taken as the answer, not as a notice.

`capture --map FILE --test ID --scope N=FILE.csv... [--time-unit s|ms|us] [--into FILE]
--out FILE` turns a scope's CSV exports into the testbench's readings file, for the radio
harness's RF-path tests (tb/v1.1 readings.py `capture`). It reads only files.
- One CSV per trigger (`--scope 0=t0.csv --scope 1=t1.csv`; trigger 0 is the test's start). A
  CSV has the time first, then one column per channel; scope settings above the header are
  skipped.
- Each trigger's capture becomes `"scope T<n>": [{"kind", "value", "t_ms"}, ...]` under the
  test's id, `t_ms` from that trigger.
- The kinds are the testbench's: relay, tr, send, rf, key, atu_recall, reduce, tune_power,
  atu_relay.
- The map file says, per kind, which scope channel is which line, as `CHANNEL[!]@PROBE`:
  - `!` marks a line active low;
  - the probe point uses the testbench's names from HIS 85 (`PF4`, `PF6`, `PC7`, `PH11`,
    `A0`-`A7` for the chain A bits, `PA11`, `PA10`, `PD13`, `PG2`, `PG5`, `PB12`, `detector`);
  - `threshold=` is in the channel's unit (else mid-swing; a line that does not move needs
    one), and `hysteresis=` is a fraction of the swing (0.1).
  The kinds work like this:
  - level kinds give an event at each change (tr: every line active; key: from the first line
    active to the last back);
  - pulse kinds give value 1 at each active edge;
  - a bus (relay, atu_relay) is `bits CH@A0 ... latch CH@PA11`, read at the latch edge through
    the operator's `KIND.decode BITS = VALUE source=WHERE` rows.
- The testbench's rules:
  - trigger 0 also gives each level and bus kind's state at t_ms 0; later triggers give
    changes only;
  - a bus (relay, atu_relay) gives a latch event only when the decoded value differs from the
    last one written (that trigger's earlier event, or the previous trigger's last), since the
    bench reads every relay event as "a relay moved";
  - events before a trigger are dropped;
  - an empty capture is written as `[]`;
  - a bus pattern not in the table is never guessed: that trigger is left out whole (exit 1),
    since a capture without the kind would read as "no such event".
- The map (probes, RX levels, decode rows and their sources) goes into the file as `"scope
  map"`.
- `--into` merges into the operator's readings file: other entries are kept, and this test's
  scope keys are replaced. `--out` is never overwritten.

`preflight <host>` is the read-only look before a radio day. It shows:
- IDENTIFY and P2 discovery;
- the record's `tx` bits 1 and 4, DDC0 and its rates, `status_fill` (forward, reverse, supply)
  and the TX ranges with their maximum;
- the calibration set against the freeze rule, and the filled bits of a P-SEN-1 entry;
- the session owner, the update state, the secret, `SAFETY_STATE` and `FAULT_CODE`.

Then, for each protocol of measurement-protocols.md in the order of 0.1, it says "can start" or
"not now" with the reasons: another session, a fault, no secret, DDC0 not offered (with a
P-RX-2 already stored: the FPGA bus gate closed, since fw/v2 needs both), a word not filled, no
band above 0 W, or no ctl command yet (protocol 5). Protocol 0.7 (step 3b, 0123) comes after
2.2, and every keyed protocol "waits on step 3b" until `--rf-path FILE` names 3b's P-RF-path
file and the build on the radio shows its values. The file must be a P-RF-path file that
`measure check` passes with verdict pass and one filter bit per `tx_band` entry. fw's start lines
in the log since the last start (fw/v2-m1 0bb3282) must then match it: "measurement build:
P-RF-2 <hex|none> P-RF-3 <hex|none>" its `encoded` P-RF-2 and P-RF-3, and "measurement build:
chain A bits ..." its `chain_a_bit` (a digit per entry, `-` for none). No lines, other values or
a log not read keep the gate shut, and the difference is named. The ring holds about 80 entries:
with no start entry left either, preflight says the log may have wrapped and asks for a restart.
A P-RF-2 in the stored set is named on the keyed protocols, with its `t_settle`, as the one in
force (0123 point 2; fw 08d43d6). The bands step 3b left not keyable
are named on each keyed protocol. The power-off rule of 0127: preflight reads
the log (A1.7). A keyed protocol waits while the log shows "rf-path test latches ..." (a 5-byte
test state, step 5) since the last "start after power-on". A brown-out start does not count.
Once step 5 is known, from the log or from the 3b file's `0.7-4` rows, a keyed protocol also
waits for `--dc-removed`, the operator's word that DC power was removed since step 5. No register
can prove it (spec c54361ab). What the radio cannot show is a "note",
never a guess: with `tx` bit 4 = 0, each keyed protocol notes that a key needs the measurement
flag of a measurement build (0105), which only an authenticated request shows. Exit 3 if a part could not be
read; it asks for no secret and writes nothing to the radio.

`preflight HOST --flash-before FILE` and `--flash-after FILE` frame the SWD flash of a
measurement build (checklist 4.5 (a1), spec 72d7ef6; never through install, since a trial is
never confirmed). Before: IDENTIFY tag 23 names the running slot, tag 10 is not 1 (trial boot) or 3
(installer; 2, rolled back, is noted and accepted: it stays until the next `UPDATE_ACTIVATE`), and
`UPDATE_STATUS` is idle (no staging open); it prints the slot's sectors (tag 25) and writes the
radio's MAC and slot to FILE. After the flash and the reset: the same MAC and slot, no trial,
discovery byte 23 non-zero, and fw's two start lines in the log since the last start, "measurement build: P-RF-2 ... P-RF-3 ..."
and "measurement build: chain A bits ..." (fw/v2-m1 0bb3282). Byte 23 and those lines are the proof
that a measurement build runs: no version string ends in `-measure` (0105 addendum, spec
9742786a). Exit 1 when a check
fails, and `--flash-before` then writes no file.

`measure check FILE...` checks data files against measurement-protocols.md 0.5 and the value
forms ctl knows (1.3 P-RX-2, 2.6 P-SEN-1, 3 P-SEN-2, 4 P-SEN-3, 6.2 P-PWR-1). It lists every deviation:
- a missing or unknown field, a wrong type, an integer written with a fraction or outside its
  type;
- the MAC, date and source forms;
- a reading that is not a flat object or has no `used`;
- a verdict that does not follow from the checks, or a pass with no used row;
- `encoded` without a pass, on a board value, or not equal to the bytes from `value`;
- the value's form and the Table P-1, P-2, P-3 and P-4 rules, in a file whose verdict is pass.
  A fail or open file is judged on its form only: its value may be partial or placeholders
  (0.5, spec 98b5fb00);
- a file name that does not follow from the MAC, parameter and date.
A file passes only with none; exit 1 if any file deviates. It reads files from any tool, with
its own JSON parser. A parameter whose form ctl does not know is itself a deviation.

`report day DIR [--out FILE.tar]` packs a radio day's folder as one archive for spec to take as
data: every file under DIR (data files, CSVs, result files, logs, sub-folders), with
`SHA256SUMS` (sha256sum format), `summary.txt` and `summary.json` (each data file's parameter,
verdict, date and failed checks; what was left out). The default archive is `<DIR>-day.tar`
beside the folder, never overwritten.
- Left out and named: a secret or key file (by its name, or a file that is 64 hex digits) and
  earlier archives.
- A file that holds the local home folder's path stops the archive (exit 1, nothing written):
  take the path out first.
- It reads only the folder; no radio is asked.

The radio-day rehearsal, `tests/radio_day.rs`, runs the measure commands in the order of
measurement-protocols.md 0.1 through the binary: supply, `measure rx` twice, `rx1-file`, the
keyed sweeps (2.3, 2.4-cw, 2.4-two_tone, 2.5 at 25 and 100 ohm, 6.2 twice), `sen1-file`,
`pwr1-file`. It runs against `tests/common/bench.rs`, a fake radio on a fake bench whose words
follow the bench state (supply, generator, load) the test sets, and types the operator's
readings at each prompt. Every data file must come out with verdict "pass".
`G7250_RADIO_DAY_DIR=DIR` keeps the files. The fake is not a model of the G7250.

The measurement tools are built on the P2 client. Each writes what it measured. Fitting and
deciding values happen offline, and a value goes into the calibration set (A1.12) only after
its own confirmation.

- `measure sen <host> --out FILE.csv --ref NAME... [--window S] [--points FILE]` is the P-SEN
  logger (P-SEN-1, P-SEN-2, P-SEN-5). It runs a receive-only session and never arms or keys.
  - At each point, type `LABEL NAME=VALUE...` with what the reference instruments show (a
    power meter, a supply meter, a thermometer). An empty line or `q` ends the run.
  - Over the window, the tool takes the High Priority status raw words (forward, reverse,
    exciter, supply, ADC0 maximum; count, mean, minimum, maximum; B9.3) and the overload count.
    Then it reads the telemetry registers with `SENSOR_VALID` (group 3): those the record's
    `tlm_desc` names (B4.8, "a register is present when it has a descriptor"), so none that
    the radio does not have is asked. A missing or malformed record gives the whole group.
  - A telemetry cell is empty when its register was not read, or when `SENSOR_VALID` does not
    hold its bits (an invalid value is not a 0; fw/v2 keeps every value invalid until P-SEN-1
    is decoded). `measure pwr` does the same.
  - Each point is one CSV row. The file must not exist beforehand.
  - The columns `raw_pa_temp0..3` and `raw_pa_current` stay empty. B9.5 puts those raw words on
    the management channel, but no command reads them yet (question to spec, 2026-11-30).
  - The keyboard is read on its own thread, so the session keeps its keepalive while you type.
  - A High Priority status field the firmware does not fill (record `status_fill`, B4.8) is
    logged as empty cells, not as 0. That includes the overload count while byte 5 is not read
    (Table B9-1). `p2 session` shows such a field as "not filled", and `measure pwr` leaves its
    cells empty too.
- `measure rx <host> --secret-file F --params FILE --f0 HZ [--delta HZ] --backup FILE
  [--result FILE] [--compare FILE] [--keep] [--meter --rf-off-mw MW]` is the T-B6-28 confirmation of a candidate P-RX-2
  (Annex P "P-RX-2 route", 0060). It never arms or keys. The candidate values come from the
  logic capture on the radio, not from this tool. After the verdict, one line (also a `#` line
  of the result file) puts the session's unintended DDC0 loss beside `GET_STATS` `rx_lost`
  ("agree" or "differ by N"; 0130).
  1. The stored calibration set is read and saved to `--backup` (the file must not exist). With
     record `streams` bit 0 = 0 while the stored set already holds a P-RX-2, the run is refused
     here: on fw/v2 DDC0 needs P-RX-2 and the FPGA bus permit together, so the closed bus gate
     is the only cause left.
  2. The candidate goes in fw/v2's candidate form: a `SET_CALIBRATION` with the source exactly
     `p-rx-2-candidate` and P-RX-2 (Table P-1 encoding) as its only entry.
     - A prx2-candidate test build takes it into RAM, never the store. The reply's id is the
       payload's SHA-256 for every set, so it cannot tell a candidate from a stored set. The
       tool reads the stored set back instead: its id must still be the old one. Otherwise the
       radio stored the candidate, and the run stops and names the backup to put back.
     - A product build answers 48, and nothing is written.
     - The candidate ends at the next reset or calibration write, not at a session end.
     - If the record still shows `streams` bit 0 = 0 with the candidate taken, the bus gate is
       closed, and the run stops before measuring.
  3. At every rate in the parameter file, the tool tunes DDC0 to F0 and checks that DDC0 runs.
     It asks for the generator at F0 + DELTA, then F0 - DELTA, and captures I&Q. It finds the
     tone with a Hann-windowed FFT and checks:
     - the offset is within 10 Hz + 1 ppm;
     - each image is at least 30 dB down;
     - the level spread over the rates is within 1 dB (1.2-d);
     - writing the frame keys nothing (1.2-a, measurement-protocols.md 1.2).
       - The session starts with DDC0 off and takes 0.5 s of forward-power words (High
         Priority status bytes 14-15) as the idle value.
       - It then watches the word through every frame write (each rate) and capture. 1.2-a
         passes only if the word stays within 4 counts of its idle maximum and `TX_STATE`
         never shows keyed.
       - `--meter` asks the wattmeter's highest forward reading at the end, against
         `--rf-off-mw` (`P_rf_off` is pending P-RF-3, so the bench sets it). If the record
         says the forward word is not filled, `--meter` is the only way to pass 1.2-a.
  4. The radio refuses a calibration write with 57 while a session runs, and a stop takes
     effect only once it has handled it. So the candidate's write (it may follow another
     command's session at once) and the `--keep` write (right after this run's stop) try a 57
     again every 250 ms for up to one second.
  5. Nothing in the store changed, so nothing is restored. With `--keep` and a pass, the stored
     set is written with the candidate (every other entry kept, checked by reading it back). A
     candidate left in RAM after a run without `--keep` is ended by `g7250ctl restart ADDR --secret-file F`, or by
     the next calibration write.
  - `--result` writes one line per rate, then the verdict lines as `#` comments (for the
    P-RX-2 data file). `--compare` checks a run after a power cycle against
    an earlier result (levels within 1 dB, offsets within 10 Hz).
  - Parameter file: `flags`, `tuning_offset`, `other_word`, `word19`, and one line per rate:
    `rate = KSPS byte0=0xNN bytes9_18=<20 hex digits>`. The u32 words are MSB first, in frame
    order. The rate index is byte 23 of the captured frame (0, 1, 2, 3 for 384, 192, 96, 48
    kS/s), so the tool derives it from the rate. An `index=N` on the line must agree (Table
    P-1, spec 8da4764).
  - On emu's instance (no test build) it stops at "DDC0 does not run: not offered by this
    firmware" and restores the set with the same id.
- `measure rx1-file <host> --meta FILE --params FILE --capture FILE.csv --run1 FILE --run2
  FILE --out-dir DIR` writes the P-RX-2 data file of measurement-protocols.md 0.5 and 1.3.
  Nothing is written to the radio.
  - It reads the unit as `sen1-file` does.
  - `--params` is the candidate file of `measure rx`. `--run1` and `--run2` are the `--result`
    files of its two runs; the second is after a power cycle, with `--compare`. Result files
    from before 8a01fb0 lack f0 and the images, and are refused.
  - `--capture` is the logic capture of 1.1, one row per 0x01 frame: `capture_time`,
    `rate_ksps`, `freq_Hz`, `settings` (`default`, or the one setting changed in step 4) and
    `frame_hex` (all frame bytes, at least 24).
  - Checks:
    - 1.1-a: every rate at two frequencies or more;
    - 1.1-b: bytes 0 and 9-18 the same at every frequency;
    - 1.1-c: no byte used (0, 9-23) changes with another setting;
    - 1.3-a: the parameter file agrees with the capture (bytes, rate index = byte 23, and the
      two u32 words from the capture at its lowest frequency);
    - 1.2-a and 1.2-e: from the runs' verdict lines;
    - 1.2-b to 1.2-d: recomputed from the runs' numbers;
    - 1.3-b: the value holds exactly the rates both runs measured.
  - The value is the 1.3 form. Only with every check passed is the verdict "pass" and the
    Table P-1 bytes are in `encoded`.
- `measure pwr1-file <host> --meta FILE --sweep FILE.csv... [--settle-ms MS] --out-dir DIR` writes the P-PWR-1
  data file of measurement-protocols.md 0.5 and 6.2. Nothing is written to the radio.
  - It reads the unit as `sen1-file` does, and the TX ranges from the record.
  - `--sweep` names each `measure pwr --section 6.2` CSV of this unit; the second run gives
    the repeats.
  - A row is used if it is a keyed 6.2 step with a wattmeter reading that did not stop the
    sweep and was not limited by the radio (`REDUCE`, a limit limiting): "a point the cap
    stops is left out". A drive read more than once in a set enters the value as the mean of
    its readings.
  - Checks:
    - 6.2-a: power increases with drive;
    - 6.2-b: every point read at least twice, each reading within 5 % of the point's mean;
    - 6.2-c: one set (the mean over the bands) if every band is within 5 % at every point,
      else one set per band;
    - 6.2-d: every `tx_band` entry with a maximum above 0 W has points;
    - 6.2-e: the rules of Table P-4 (2 to 32 points per set, drives increasing, 1 or
      `tx_band_count` sets). With one set per band, a 0 W entry's set is that of the highest
      band measured, marked `copied_from` (spec 6670be7e; O5, confirmed by ON8ST,
      spec f2f8b7e6).
  - The value is the 6.2 form; `encoded` holds the Table P-4 bytes only when every check
    passes.
  - `--settle-ms MS` re-derives the raw columns from the sweeps' words files, as for
    `sen1-file`. The value is the wattmeter's, so only the readings' raw columns change.
- `measure supply <host> --out FILE.csv [--points FILE]` is step 2.2 of the P-SEN-1 protocol
  (spec analysis/measurement-protocols.md 2.2, spec/draft cf08668): the supply constant, no RF.
  It runs a receive-only session and never arms or keys.
  - At each supply setting, type `LABEL supply_set_mV=VALUE dmm_mV=VALUE` (the protocol's
    settings are 11.8, 12.5, 13.2, 13.8, 14.5, 15.2 and 15.8 V). An empty line or `q` ends the
    run.
  - The tool takes 20 supply words (bytes 49-50) from the High Priority status of its own
    session: source `hp_status`. (`GET_SENSORS_RAW`, 0098, is the source of protocols 3 and 4.)
  - Columns: `unix_time`, `label`, `supply_set_mV`, `dmm_mV`, `words`, `raw_mean`, `raw_min`,
    `raw_max`.
- `measure sen1-file <host> --meta FILE [--supply FILE.csv] [--power FILE.csv...] [--settle-ms MS] [--n-divisor N]
  [--coupler 1|2] [--envelope-samples] --out-dir DIR` writes the P-SEN-1 data file of
  measurement-protocols.md 0.5. Nothing is written to the radio.
  - It reads the unit's MAC, serial and build from the radio (IDENTIFY, P2 discovery) and
    `tx_band_count` from the record. Every data file's `build` holds `fw_version` and `beta`
    (discovery bytes 22 and 23), `version_string` (IDENTIFY tag 4, MAJOR.MINOR.BUILD) and
    `start_lines`, fw's "measurement build:" lines from the log since the last start (spec
    bb2b5d7a; none for a release). A serial in the meta file must match the radio's; if the
    radio reports none, the meta file must give one.
  - The meta file holds `KEY = VALUE` lines: `operator`, `serial`, `supply_mV`, `ambient_mC`, and
    one `equipment = ROLE, MODEL, SERIAL, CAL_DATE` per instrument.
  - The fits are those of B9.3, least squares through the origin: V against x / N gives `c`;
    √W against x / N gives c1 / √c2, with c2 = 50 (2.1).
  - The exciter is not fitted. Its word measures before the PA and the wattmeter reads after it
    (open point O7). Its words stay in the readings; `filled` bit 2 stays clear, and its c1
    and c2 are 0.
  - Checks, by the protocol's ids:
    - 2.1-N: N given, from HIS-11; 2.1-coupler: 1 or 2, from HIS-08;
    - 2.2-a: each point within 1 % or 50 mV; 2.2-b: 20 words and a spread of at most 4 counts;
      2.2-c: seven points;
    - 2.3-a: forward within 5 % of the wattmeter, at every point from 10 % to 100 % of the cap
      in force (the sweep's drives are chosen for that range); 2.3-b: one set or one set per band; 2.3-c: the
      formula fits; 2.3-d: every `tx_band` entry with a maximum above 0 W, with five drive
      points. A 0 W entry (50 MHz until P-PWR-2) is named, not keyed, not missing; with one set
      per band its set is the highest measured band's, marked `copied_from` (spec 98b5fb00; O5,
      confirmed by ON8ST, spec f2f8b7e6);
    - 2.4-a: the detector kind from the two-tone / CW ratio;
    - 2.5-a: reflected within 10 %, both loads; 2.5-b: below 1 % into 50 ohm;
    - 2.6-a: the rules of Table P-2.
  - The file is named `<mac>-P-SEN-1-<YYYYMMDD>T<HHMMSS>Z.json` after the first reading's UTC
    time, and is never overwritten. Every CSV row is a reading, with `"used"` on the rows the
    fits take.
  - Only when every check passes does the verdict read "pass" and the file hold `encoded` (the
    Table P-2 bytes). The tool then prints the `calibration add` line that stores it. Otherwise
    it exits 1.
  - `--settle-ms MS` re-derives each power file's raw columns from its `.words.csv` with that
    settle time (the packets at MS or later after the PTT edge). Such rows carry a `settle_ms`
    column. A step with no packet that late is refused: a longer key is needed.
  - The power CSVs come from the keyed steps (2.3 to 2.5, under 0105). `--power` is
    repeatable, one file per sweep; the files must have the same columns. Their columns:
    `unix_time`, `section` (`2.3`, `2.4-cw`, `2.4-two_tone` or `2.5`), `band_index`, `freq_Hz`,
    `drive`, `load_ohm`, `keyed_ms`, `words`, `meter_fwd_mW`, `meter_rev_mW`, `raw_fwd_mean`,
    `raw_fwd_min`, `raw_fwd_max`, `raw_rev_mean`, `raw_exc_mean`.
- `measure rxlevel <host> --out FILE.csv --f0 HZ [--rate KSPS...] [--samples N] [--points FILE]
  [--iq DIR]` is the receive level log: the DDC0 data at known input levels (P-RX-2 level per
  rate, P-SEN-5). It runs a receive-only session and never arms or keys.
  - It reads the record first: with `streams` bit 0 = 0 (DDC0 not offered, B6.1) it stops at
    once with exit 1. Without `--rate` it logs every rate of `ddc_rates`.
  - At each point, type `LABEL dbm=VALUE hz=VALUE` with the generator's level at the antenna
    port and its frequency, or `LABEL off` with the generator off. An empty line or `q` ends
    the run. Labels are letters, digits, `_`, `-` and `.`, each used once.
  - At every rate it tunes DDC0 to `--f0`, checks `STREAM_STATUS` (a DDC0 that does not run
    ends the run with its reason, exit 1) and captures `--samples` I&Q (default 16384).
  - One CSV row per point and rate. The raw values: samples, lost packets (sequence gaps), mean
    I and Q, the largest sample, the ADC0 maximum and overloads of the status packets (empty
    where `status_fill` says not filled). The analysis: the tone's offset, level and image
    (the FFT of `measure rx`), whether the offset is the generator's within 10 Hz + 1 ppm, and
    the noise density in dBFS/Hz (median bin).
  - `fs_dbm` is the generator level minus the tone level: the level at ADC full scale, the
    value P-SEN-5 asks for (Table P-4, 0106). It is left empty on a row with an
    overload, a sample at 90 % of full scale or more, or a tone away from the generator's
    offset; the `note` column says which. The summary per rate shows the mean and spread; the
    fit is offline.
  - After the summary, one line puts the session's unintended DDC0 loss beside `GET_STATS`
    `rx_lost` read before the start and after the stop ("agree" or "differ by N"; 0130).
  - `--iq DIR` makes a new folder and keeps each capture there as `LABEL-KSPSk.txt`, one
    `I Q` line per sample in 24-bit counts.
- `measure pwr <host> --out FILE.csv --freq HZ... --drive N... [--key --power-limit-mw MW]
  [--key-ms MS] [--amplitude F] [--mode-class C] [--window S] [--rest S] [--meter | --readings
  FILE] [--section S] [--load-ohm OHM]` is the drive sweep (P-PWR-2, and the keyed steps 2.3,
  2.4-cw, 2.5 and 6.2 of measurement-protocols.md): every frequency with every drive level
  into a dummy load, one CSV row per step.
  - Preflight: the capability record gives the TX ranges (a frequency outside them is
    refused) and `tx` bits 1 and 4.
  - In the session the tool writes the session limits first: `LIMIT_TX_TIME` just above one
    key, and `LIMIT_FWD_POWER` when given (at most 100000 mW, the highest the radio takes).
    Each is written as the owner and its answer read: the value in force, and any reject such
    as LOOSER_LIMIT. With `--key` the sweep arms only when every limit is in force as asked;
    otherwise it stops before the arm and names the reject and the value in force. A dry run
    shows the outcome and goes on. Then it tries the arm and shows the result.
  - Without `--key` (the dry run) nothing is keyed. At each step DUC0 and the drive are set,
    and the sensors are logged over the window.
  - `--key` needs `--power-limit-mw`, record `tx` bit 4 = 1 and an accepted arm. Otherwise it
    stops before any step, never falling back to a dry run.
  - `--key --dry-run` rehearses a keyed line as it will run. Every check of `--key` applies:
    the usage rules, the 0105 guards, the record and its bands, the session limits in force,
    the arm, and the wattmeter lines. But the measurement flag is not set (the tool says what
    it would set), no permit is asked for, so nothing keys, and the rows' section is `dry`.
  - With `--key`, each step keys a carrier for `--key-ms` (100 to 2000 ms): PA enable, I&Q
    started before the PTT edge, High Priority packets every 100 ms, then PTT and PA enable
    clear. It logs the status words seen while keyed, then rests.
  - Key only under the radio session rules ([HIS] HIS 90), into a dummy load, with ON8ST's go.
  - On emu's instance (`tx` bit 4 = 0) the dry run goes to the end, and `--key` is refused at
    the preflight.
  - PTT is held only while a step lasts. It is clear while the operator reads the wattmeter
    and types the reading, and `key_carrier` clears it on every path, an error included.
  - `--meter` asks the wattmeter reading after each step: `fwd_mW=VALUE [rev_mW=VALUE]`, or
    `q` to stop. On a keyed sweep it also asks the PA heat spreader's thermometer (0.2: the
    PA temperature read between keyed steps). It asks once before the first key (`pa_C=VALUE`)
    and then with every reading (`... pa_C=VALUE`). Outside -10 to 60 °C the sweep stops (the
    limits of the testbench's radio-day, a bench choice), before the first key or after the
    step; let the PA cool, then go on. The reading is in the `pa_temp_C` column. `--readings FILE` reads the lines from a file. `--key` needs one of them: the
    drive rises only after the wattmeter has been read (6.2).
  - `--section 6.1` (the PA bias, protocol 6.1) and `--section 4.1` (protocol 4 step 1) key
    all-zero DUC samples: they need `--amplitude 0` exactly and one `--drive`, the drive cap in
    force. A key is at most 2 s, except in 4.1: up to 10 s (`--key-ms 10000`, the 10 s per band),
    with `measure sensors-log --label 4.1-B` beside it. Their rows go into no power file (spec
    ee10ae5a).
  - `--key` also needs `--section` (2.3, 2.4-cw, 2.4-two_tone, 2.5, 6.2, 5, 6.1 or 4.1), and on each
    frequency the drives must rise, starting at 25 or below (10 % of full scale, 0105 item 4). A
    frequency whose band maximum is 0 W in the record (50 MHz until P-PWR-2) is not keyed, except
    under `--measurement` in `--section 5` (0128): then 50 MHz keys at the flag's cap, and needs
    `--rf-path FILE`, the passing P-RF-path file with its filter bit confirmed, and `--psen1
    FILE` for 5-sen1. A dry run's
    section is `dry`.
  - `--key` also needs `--drive-cap N`, the drive cap in force (0105 item 4, spec a321d95).
    It is at most 25 at the first setting after a reset and is raised between sessions; it is
    255 once the set holds P-PWR-1. A `--drive` above it is refused: the radio would key it at
    the cap, and its row would carry another drive's power.
  - `--signal two-tone [--tone-spacing-hz HZ]` (default 1000, 10 to 5000) makes each key send
    two equal tones as DUC I&Q, generated host-side: I = A cos(2π (spacing / 2) t), Q = 0. The
    tones sit at DUC0 ± spacing / 2, each at half of `--amplitude`, so the peak envelope (PEP)
    is that of a CW carrier at the same `--amplitude`, and the mean is half of it (2.4).
    - The samples run on over the packet edges, and the I&Q stream feeds the whole key as for
      CW.
    - It keys nothing by itself; every `--key` rule above applies.
    - It goes with `--section 2.4-two_tone`, which needs it, or `--section 5` (the under-voltage
      IMD of P-PWR-2).
    - For 2.4, run the CW step (`--section 2.4-cw`) and the two-tone step with the same
      `--freq`, `--drive` and `--amplitude`, and check on the wattmeter that the PEP is the
      same.
  - The status words of a key are taken from 50 ms after the PTT edge to the end of the key
    (`SETTLE`): the detector's rise is left out. Its response time is P-SEN-2, pending; the
    50 ms is ctl's choice. Keep `--key-ms` well above it (the default is 300).
  - A keyed sweep also writes `<out>.words.csv` beside its CSV: every status packet of every
    keyed step, with the step's row in the CSV (`step`, 1 = the first data row), its time from
    the PTT edge in ms (`t_ms`, negative before it) and the raw words (`forward`, `reverse`,
    `exciter`, `supply`, `adc0_max`). If protocol 3 (P-SEN-2) gives a detector response above
    50 ms, `sen1-file` and `pwr1-file` re-derive from these files with `--settle-ms MS`, with
    no new keying.
  - The stop rules, read after every step (`TX_STATE`, `LIMIT_STATUS`, `TX_ARM_STATE`,
    `SAFETY_STATE`, `FAULT_CODE`):
    - The sweep stops, with exit 1 and "STOP: ..." in the output and on the row, on:
      - `SAFETY_STATE` not 0, or a `FAULT_CODE`;
      - a limit tripped (`LIMIT_STATUS` bits 16 and up);
      - after a key, an unkey reason other than 0 or 1 (the radio ended the key: timeout,
        underrun, limit, arm dropped ...) or the arm lost;
      - into 50 ohm, a reflected reading above a ninth of the forward reading (SWR above 2);
      - `q` at the wattmeter prompt.
    - On a frequency, the higher drives are skipped once the forward reading reaches the band
      limit (the record's `tx_band` maximum, or `--power-limit-mw` if lower), or once the
      radio limits (`REDUCE`, or a limit limiting). The next frequency still runs.
  - The CSV starts with the power columns `measure sen1-file` takes (see there), so the
    rows of a keyed sweep are its `--power` file. Then come the reverse and exciter
    minimum and maximum, the supply mean, the status packet count, the overloads, the
    telemetry and state registers, `band_limit_mW` and `note`. 6.2 rows are the P-PWR-1 data
    for `measure pwr1-file`.

## Measurement build (0105)

- `measure flag <host> --secret-file F (--cap-mw MW [--drive-cap N] [--raise] | --clear)` sends
  `SET_MEASUREMENT_FLAG` (0x0070; Table A1-2, Table M-1, Annex P "Measurement build").
  - The request is 5 bytes: the power cap (u32, mW PEP, MSB first; 0 clears the flag), then the
    drive cap (u8, 0-255 on the P2 drive scale; 25 by default).
  - The reply holds both caps in force, and the tool shows them. Each band gets the lower of the
    power cap and its own maximum.
  - The command is authenticated, followed by the end of the write session.
  - Statuses: 16, a release (not a measurement build); 17, a payload of another length; 48, a
    first power cap above 5000 mW or above the highest `tx_band` maximum, or a first drive cap
    above 25; 50, armed or keyed; 57, a P2 session runs.
  - Every reset, session end and fault entry clears the flag (0105 item 3).
- `measure pwr ... --key --measurement` sets the flag itself, just before the session, with the
  caps of `--power-limit-mw` and `--drive-cap`. It then keys under
  `KeyPermit::grant_measurement` (the key flag, the flag just set, and an accepted arm) instead
  of record tx bit 4.
- The 0105 item 4 guards apply before anything is sent:
  - a power cap above 5 W, or a drive cap above 25, needs `--raise` (between sessions, after the
    external meter was read at the cap in force);
  - every `--drive` must be at or below the drive cap.
  After the flag is set, a drive above the drive cap the radio put in force is refused too, and
  the flag is cleared again.
- The command is the protocol crate's (`Command::SetMeasurementFlag`; fw's, 0037).

## Watching another P2 host (interop)

- `scripts/p2-relay.py` is a recording relay. A P2 host talks to it as to the radio, and it
  forwards every datagram byte for byte to a radio, emulator or reference model, logging each
  one both ways. It changes no packet.
  - `--offset` (where the target has its ports) and `--source` (the target's host range) are
    always given; nothing of a bench is built in.
  - `--listen-offset` keeps the relay off ports that belong to others.
  - It forwards to an address that is not loopback only when `--target` names one.
  - Start it before the host. Otherwise the host's set-up packets go to ports nobody listens
    on yet.
- `scripts/p2-capture-check.py CAPTURE` reads the capture and lists each field value the host
  sent once, decoded against Tables B7-1, B7-2, B6-2, B10-1 and B8-2 and B11.6a (per session).
  Each value gets a verdict: OK, IGNORED, REFUSED (with the STREAM_STATUS reason),
  NOT-HONOURED, NOT-OPENED or NOTE.
- `scripts/test_p2_capture_check.py` runs the checker on `scripts/testdata/p2-faulty-capture.log`
  (one clean session and deliberate faults) and expects each verdict; `scripts/check.sh` runs it.
- g7250ctl's own baseline through the relay against tb's model (2026-11-30): every line OK.

## Capability record (B4)

- `caps <addr>` writes 1 to `CAP_REQUEST` (0x0100) on the radio's register port (7250, or
  `host:port`) from a local port that is never 7250, because the radio drops packets from
  that port (B8.5). The request does not start or take over a session (B4.5).
- Only the answer counts: a packet from the radio's address and register port with the echo of
  the request and every register up to `cap_length`, each once (B4.4 item 1). A packet without
  the echo (a register push, or a part of the unasked record of a session) is skipped. An answer
  that lacks registers or repeats one is reported as incomplete and is never shown as a record.
- No answer after 1 s: the request is sent again, at most once per second; after 5 the tool
  reports it (B4.4 item 4, exit 3).
- Every field of Table B4-1 (record version 1.1) is shown with its raw register. A field
  beyond `cap_length` is "absent" (B4.10 rule 2); bits and values the spec leaves open are
  shown raw as "not defined"; the registers of a later minor version are listed raw. An unknown
  major version is not read: the tool says the firmware is newer than itself (rule 4). `--raw`
  lists every register; `--json` gives every field's raw value and the registers.

## Return to stock (A1.8a)

- `install-stock <addr> <image> --sha256 <hash>` takes the stock image as the vendor supplies it
  and the SHA-256 the owner has for it. Before anything is sent it checks that the file has that
  hash and fits the application area (sectors 1 to 7, 917504 bytes), and asks for confirmation
  (`--yes` skips it). `--resume` asks too while the installer has not erased anything yet
  (`UPDATE_STATUS` state 3), because the point of no return is still ahead; once it is writing
  (state 4) it does not. It builds the package header itself (Table M-4: component 1, hardware
  0x00C8, version 0, slot 0) and sends `UPDATE_BEGIN` with the "foreign image" flag; the reply
  must say one-way. `--save-package <file>` also writes header and image as a package file.
- Status 56 to `UPDATE_BEGIN`: the gate is closed (until the drill F1 has shown the vendor path,
  A1.8a item 3); nothing changed.
- The blocks, the verify (55: every block again, `--verify-retries`) and `UPDATE_ACTIVATE`
  with the flag repeated; the reply says "permanent" (item 5). Nothing is read back after it,
  because the stock firmware does not speak this channel; a lost activation reply followed
  by 10 s of silence is reported as "the stock firmware has most likely started", with exit
  code 5 (not confirmed), because a pulled cable or a hung radio looks the same.
- A failure before the first erase (`UPDATE_STATUS` state 3): `UPDATE_ABORT`, and the radio
  restarts into this firmware by itself with its secret and configuration (restart needed 0;
  0074). Only an abort answered 0 is reported so; otherwise the tool says the abort was not
  confirmed and what `UPDATE_STATUS` last showed. After the first erase (state 4)
  there is no way back: the tool never aborts (that would get 60), and the installer waits for
  blocks with no time limit; `install-stock --resume` with the same image continues. Keep the
  power on: after a power loss only the vendor's update path on the controller helps. `abort`
  explains a 60 the same way.
- The installer erases the management secret with the first sector; the radio returns to this
  firmware only through the vendor's update path (item 9), with no secret set.

## Not covered

- The first install on a radio that still runs the stock firmware: that goes once through the
  vendor's update path on the controller (decision 0028, spec A1.8a item 9).

## Licence

MIT (decision 0151): Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST; the text is in
`LICENSE`. Third-party code keeps its own licence: `DEPENDENCIES.md` lists every crate.
