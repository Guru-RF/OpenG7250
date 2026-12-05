# G7250 test bench

Black-box conformance tests for the G7250 network interface. The tests take the spec as input
and run over the network against an endpoint: the reference model, the firmware in the
emulator, or the radio with the new firmware.

- Status: **r1.0.** Catalogue of 593 tests (`catalogue/catalogue.json`, built by
  `catalogue/build.py` from `product/spec/`): 586 spec tests of Annex X3 and C9 (with decisions
  0084 to 0115 accepted, and the 14 emulator tests numbered T-A3-69 to -77 and T-B10-49 to -53)
  and 7 bench tests. The bench implements 351 of them. The formats (test list, endpoint, result) are in
  `docs/testlist-format.md`.
- Location: `testbench/` in the umbrella repository, an ordinary folder (decision 0027).
- Every command line on this page is parsed by `unit/test_readme.py`, so it cannot drift from the
  code.

## Rules

- **Inputs:** `product/spec/` and the cleared HIS only. The tests never depend on how the stock
  firmware behaves (decisions 0019, 0027).
- **Black box:** a test knows only the spec and an endpoint. It does not import the reference
  model (`product/refmodel/`) or the firmware.
- **Independent of both implementations** (decision 0037): Python 3, standard library only. The
  bench uses neither the firmware's protocol crate (shared with `g7250ctl`) nor the model's code,
  and never builds g7250ctl.
- Every test carries its spec id, so a result traces back to a requirement.

## The endpoint file

Every run names an endpoint file (`docs/testlist-format.md` section 3): the radio's address, the
port map, the bench's host addresses, and the fixtures the target offers. The reference model
writes its own with `--endpoint-file`; the emulator runner writes one per run; for the radio it
is written by hand, with `"kind": "radio"` and no fixtures.

## Targets

### The reference model

Build it, start it, and point the bench at the endpoint it writes:

    cargo build --release --manifest-path ../product/refmodel/Cargo.toml
    ../product/refmodel/target/release/g7250-refmodel --port-base 8000 --tx unlocked --endpoint-file ep.json
    python3 -m testbench run --endpoint ep.json --test T-B5-08
    python3 -m testbench run --endpoint ep.json --tests tests.json --json -o result.json

`--tx unlocked` simulates a complete calibration set (TX may arm and key); `--tx locked` has none
(record `tx` bit 4 = 0), as a radio before calibration. A model gives each port at its base plus
the spec port, so several run side by side; a base must keep clear of the spec ports 1024 to 7251
and of 30000 to 38299 (the emulator runner's). The other options: `--cal`, `--f1`, `--relays`,
`--underrun`, `--t-rf-off-ms`, `--ip`, `--netmask`, `--mac`, `--control`.

`tools/run_refmodel.sh` does all of it in one step: it builds the model, finds a free port base,
starts it, runs the implemented v1.0 tests and stops it:

    tools/run_refmodel.sh out --tx locked

### Proposed decisions on the model

Decisions still proposed run on a model started with `--proposed <id>`; each test that judges
one says so, and the endpoint lists the switches (`model.proposed`). On this branch (tb/v1.1):

    ../product/refmodel/target/release/g7250-refmodel --port-base 11000 --tx unlocked --proposed 0091a --proposed 0107a --endpoint-file ep.json

The branch tb/proposed (local, not pushed) carries the rest, with its own bench and model
(0084, 0085, 0086, 0089, 0090, 0094, 0095, 0098, 0099, 0100, 0101, 0102, 0103, 0105, 0106, 0108,
0110), for example (tb/proposed):

    ../product/refmodel/target/release/g7250-refmodel --port-base 11000 --tx unlocked --proposed 0094 --proposed 0105 --endpoint-file ep.json

### The emulator

The emulator side (re/emu, not read here) runs the bench against the firmware image with its own
runner and endpoint (`kind: "emulator"`, with fixtures such as hw.observe, flash.log, power.cut).
The bench gives it a test list:

    python3 -m testbench list --target emulator -o tests.json
    python3 -m testbench list --target emulator --implemented -o tests.json

and takes back a result file in the format of `docs/testlist-format.md` section 5. Waits that
judge something hold for the emulator's own clock (hw.observe), so a slow emulator neither loses
a late answer nor lets a late packet pass a negative (`docs/host-clock-audit.md`).

### The radio

`radio` runs a list on the real radio, behind a TX guard that refuses every TX request and arm
unless the run allows it (`testbench/radio.py`):

    python3 -m testbench list --target needs-radio --section A3 --section B11 -o m3.json
    python3 -m testbench radio --endpoint radio.json --tests m3.json --plan
    python3 -m testbench radio --endpoint radio.json --tests m3.json --operator -o result.json
    python3 -m testbench radio --endpoint radio.json --tests m3.json --allow-key --dummy-load --operator -o result.json

- `--plan` sends nothing: what each test can give at most on that endpoint.
- Keying needs `--allow-key` and `--dummy-load` (the dummy load on both ports, HIS 90) and the
  test's pending Annex P parameters given with `--param` (a refused request is a part, never a
  pass); `--no-arm` refuses arms too.
- `--operator` asks at the terminal for the set-up confirmations and the instrument readings
  (wattmeter, scope times); `--readings FILE` takes them from a file instead (below).
- `--feed-approved` lets a test's declared quiet or zero I&Q feed run on the radio (until ON8ST
  answers on the feed).

A dry run puts the reference model (or an emulator) in the radio's place, with the same guard:

    python3 -m testbench radio --endpoint ep.json --tests m3.json --dry-run --readings readings.json -o result.json
    python3 -m testbench radio --endpoint ep.json --test T-A3-36 --dry-run --allow-key --dummy-load --param P-PWR-2=dry-run --readings readings.json

### The drill and the radio day

The drill is a scripted sequence toward the first transmission, with a stop on every safety check:

    python3 -m testbench drill --endpoint radio.json -o drill.json
    python3 -m testbench drill --endpoint ep.json --dry-run

The radio day runs the first radio runs in the order of spec
`analysis/measurement-protocols.md` 0.1 (stage 1 no RF, 2 receive, 3 keyed at 5 W on the
measurement build, results not counted, 4 keyed conformance on a release build), with the stop
rules of 0.2:

    python3 -m testbench radio-day --endpoint radio.json --operator -o day
    python3 -m testbench radio-day --endpoint radio.json --stage 2 --readings day.json -o day
    python3 -m testbench radio-day --endpoint ep.json --dry-run --allow-key --dummy-load --readings day.json -o day

## The readings file

An operator's inputs as JSON, `{"<test id>" | "*": {"<key>": value}}`, a test's own entry first
(`testbench/readings.py`; `radio-day`'s own set-up under the id `radio-day`):

- a confirmation is `true` or `false` ("loads keyed": true);
- a reading is a number in the unit the prompt names ("supply V": 13.8);
- a scope capture is `"scope T<n>": [{"kind", "value", "t_ms"}, ...]`, one list per trigger, timed
  from that trigger (`g7250ctl capture` writes it from a scope's CSV; probe points from HIS 85).

Every answer goes into the result's `readings`, with its source (`operator` or `file:<name>`).
`unit/testdata/capture-t-a3-27/` is a worked example.

## Results

- `run` and `radio` print one line per test, or JSON lines with `--json`; `-o result.json` writes
  the result file (`docs/testlist-format.md` section 5: status pass, fail, skip, blocked, error,
  with the checks, the parts not run and the reason).
- `radio-day -o DIR` writes one result file per stage and `radio-day.json`, the day's log (exit 1
  on a stop).
- `docs/model-coverage.md` lists what the model cannot judge, by gap.

## The bench's own tests

    python3 -m unittest discover -s unit -t .

## Licence

GPL-3.0-or-later, © 2026 ON8ST (decision 0018).
