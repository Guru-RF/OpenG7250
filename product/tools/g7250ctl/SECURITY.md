# g7250ctl and the radio's secret

The radio's management secret is 32 bytes (64 hex digits; spec A1.10). Whoever holds it can
change the radio's configuration, calibration and firmware. This note says where g7250ctl
reads it, what it does with it, and what it never shows.

## Where the secret is read

- From a file named with `--secret-file FILE`: 64 hex digits, either case, with whitespace
  around them ignored.
- Otherwise from the environment variable `G7250_SECRET`, in the same form.
- Never from the command line. No option takes the secret's value, because other users (the
  process list) and the shell history would see it.
- `change-secret` reads the old secret as above, and the new one from `--new-secret-file
  FILE` or makes it with `--generate FILE`.

The commands that take it are those that write:
- `set-secret`, `change-secret`, `end-session`, `restart`, `factory-reset`, `switch-level`
  and `clear-log`;
- `config set`;
- `calibration set`, `calibration clear` and `calibration restore`;
- `measure rx`, for its candidate and `--keep`;
- `update install`, `update abort` and `update rollback`;
- `return-to-stock`, `vendor-recovery` and `install-stock`.

Reading commands (`discover`, `info`, `stats`, `logs`, `config get`, `calibration get`, `p2
...`) never need it.

## File modes

- A secret the tool makes (`set-secret --generate FILE`, `change-secret --generate FILE`) comes
  from the operating system's random source.
  - It is written to a new file. An existing file is never overwritten.
  - The file is synced to disk before the secret is sent, so a crash cannot leave a radio
    with a secret that exists nowhere.
- On Unix that file is created with mode 0600: owner read and write only.
- When the tool reads a secret file that others can read (any group or other permission bit
  set), it warns on stderr and goes on:
  `warning: FILE: the secret file can be read by others (mode 644): chmod 600 it`.
- On Windows the tool cannot restrict the file. It takes the access rights of its folder, and
  the tool says so when it writes one. Keep secret files in your own profile folder, not in a
  shared one.

## What is never printed or logged

- **The secret itself**: not on stdout or stderr, in text or `--json`, and not in an error.
  - A secret that does not parse is reported by its form ("a secret is 64 hex digits"), never
    quoted.
  - The type's `Debug` shows `Secret(..)`.
- **The HMAC key, which is the secret.** Every authenticated request carries
  HMAC-SHA256(secret, challenge ‖ header ‖ payload) as its trailer.
  - The trailer is on the wire by design, but it is not the key, and it is valid for one
    challenge only.
  - The tool does not print trailers either.
- **The CHANGE_SECRET mask**, HMAC-SHA256(old secret, "G7NS" ‖ challenge). It is made only to
  mask the new secret for the radio, and is not kept or shown.
- **Files the tool writes** (calibration backups, readings, data files, captures) hold no
  secret. `p2 session --trace` shows P2 packets, which carry none.

In memory, the tool zeroes a secret when it is dropped. That is best effort: it does not
cover copies the compiler made.

## On the wire

- `SET_FIRST_SECRET` carries the secret in the clear (spec A1.10, a known risk). Set the first
  secret on a network you trust, in the first-secret window after the first start or a
  factory reset.
- `CHANGE_SECRET` sends the new secret masked, signed with the old one. The tool then ends the
  write session with a request signed with the new secret, which checks the change.
- Every other authenticated request sends only its HMAC trailer.
- Replies are not authenticated, so the tool reads writes back (see README, "Secrets and
  authenticated commands").

## Tests

- `tests/writes.rs`, `no_output_path_prints_the_secret`: runs every command above that a
  local fake radio can answer, in text and `--json`, against the fake, which checks the HMAC.
  - Each is run with the secret from a file and from the environment, and with a wrong
    secret.
  - It also runs a file with a bad digit, and environment values that are too short or too
    long.
  - Both `--generate` forms are run, and the secrets they made are added to the check.
  - No 8-byte run of any of those secrets may appear in stdout or stderr, as hex in either
    case or as raw bytes.
  - A planted partial print of the secret fails it.
- `src/secret.rs` unit tests:
  - parse errors do not quote the input, and `Debug` hides the value;
  - a generated file is 0600 and never overwritten;
  - the warning appears for a 0644 file and not for 0600.
