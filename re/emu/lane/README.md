# lane: the run scripts of an emulator lane

The scripts a lane uses to run the emulator regression and product images under the same rules on every host.
They take the tree from their own location (re/emu); other paths come from the environment or
`local.config` (git-ignored; key names in `config-template.txt`). Run them from re/emu, with list files given
relative to re/emu. They need bash, python3 (with PyYAML), sysctl and uptime (macOS), Renode at
`tools/renode-1.17.0` and, for the stand-in bench parts of m1_smoke, arm-none-eabi-gcc.

The gate (lib.sh `gate`): a run or part starts only when the 1-min AND the 5-min load have both been below the
lane's gate for 60 s: the local.config key `lane_gate`, default 8 (`G7250_LANE_GATE` wins; its value per host and
lane count comes from the calibration runs). Load is sampled every 5 s; a run or part with a 1-min sample over 30 is
spoiled, does not count, and is repeated alone (at most 3 tries). Every start line in the load logs ends with the
lane's gate and port base ("| gate 8 port_base search"), so a run shows what it ran with. A lane's port base:
`lane_port_base` (`G7250_LANE_PORT_BASE`), one of 10000, 17500, 25000, 32500, 12500, 15000, 20250, 28250 per lane on a host (lanes 1 to 4 the first four, as before; 5 to 8 the others, since 2026-11-30).

| Script | Use |
|---|---|
| `take_images.py <fw image folder> <name>` | import an image folder from its own SHA256SUMS only: a listed file missing or with another sum fails, unlisted files are not copied, test/ files are also copied to the top byte for byte (where mklist and the bench open them), an existing other import is not overwritten |
| `tb_extract.sh <tb commit>` | the bench at that commit into `.private/tb-<commit>` (from git, archived from the repo root); fails (exit 3, extract removed) unless the package `testbench/testbench` is there and the file count is git's |
| `mklist.py <tb commit> <image folder> <out json> [ids...] [--lanes N --times <result.json> [--fixed-lane K]] [--part quiet\|soft [--timing <file>]]` | the bench's emulator list with the image's package params; with --lanes, N part lists and a manifest (below); with --part, only the quiet or the soft part of a counted run (below) |
| `prun.sh <image folder> <tb commit> <list> <run id>` | one product run, load sampled (no gate); then its `run-info.json` |
| `run_info.py <run id> <image folder> <tb commit> <list> <exit> <started>` or `--show <run id>` | `.private/product-runs/<run id>/run-info.json`: the bench commit and whether the extract the run used is git's tree file for file, the emulator commit and its dirty count, the image, list and lane settings (the runner's result.json gives the bench as unknown); `full_cmp.py` prints it per run, and `--merge` stops with SPLIT ERROR when the parts ran different bench or emulator commits |
| `diag_gated.sh <image folder> <tb commit> <full list> <prefix> <id>...` | each test alone, gated, spoiled tries repeated |
| `full_gated.sh <image folder> <tb commit> <full list> <run id>` | a full run, gated, spoiled tests repeated alone |
| `quiet_part.sh <emulator commit> <image name> <tb commit> <run name>` | a counted run's quiet part in tree 1, at the soft part's emulator commit, for an rgate job started with `bash -c` (jobs get no stdin since 2026-12-09) |
| `diag_break.sh <image folder> <image name> <tb commit> <test id> <tries> <run prefix>` | diagnostics, never counted: one test alone up to <tries> tries with the runner's entry hooks (default the panic and erase entries), stopping at the first panic; imports the image folder by its SHA256SUMS |
| `span_free.py` | run in a tree's re/emu: is the tree's lane port span free now (free, or busy with the holder named by lsof as far as this user sees); `multi_lane.sh` asks it for every tree before any lane starts, waits up to G7250_SPAN_WAIT_S (600 s), then refuses (exit 3) rather than lose a lane (2026-12-11). During a lane, a span bound by another process between tests is waited out by the runner's Bridge, up to G7250_SPAN_WAIT_TEST_S (900 s, retried every 15 s), recorded on the test's result as emulator.span_waited_s; past the bound the error names the wait and the holder (2026-12-12) |
| `mklist.py ... --emu-build` | an emulator test build's evidence run only (BUILD.txt emu_keys_build or emu_ddc0_build: true), never a count: absent package files leave their parameters out; the runner notes "no packages: emulator test build (Annex P)" on the rows that need them |
| `mklist.py ... --emu-build --uncounted` | also a measurement build (BUILD.txt measurement_build: true), as a trial part only: the list and result.json carry `uncounted: true`; never joined into a count line (2026-12-23; spec 0109) |
| `regr_gated.sh <prefix> [parts]` | the regression: parts `1 2 3 acc` (three M1 smokes, A-to-E) by default |
| `multi_lane.sh <prefix> <parts> <tree 1> <tree 2> [...]` | N lanes on one host as one job: `regr_gated.sh <prefix>-l<k>` in each tree at once, each under its own local.config (gate, port base); a host sampler (`<prefix>-host5s.txt`); the summary (`<prefix>-multi.txt`: per lane start, end, wall, exit, and the overlap); non-zero if any lane is |
| `multi_lane.sh --full <image folder> <tb commit> <split base> <prefix> <tree 1> <tree 2> [...]` | a split full run as one job: lane k runs `full_gated.sh <image folder> <tb commit> <split base>-lane<k>.json <prefix>-l<k>` in tree k (the split base relative to each tree's re/emu); nothing starts unless every tree has its lane's list, the manifest and the bench extract; the same sampler, summary and exit |
| `spoiled_tests.py <run id>` | the tests of a run with a 1-min sample over 30 in their window |
| `full_cmp.py <run> [earlier run]` or `--merge <run 1> .. <run N> --manifest <m> [--earlier <run>] [--out <json>]` | the report items of a full run, or of a split run's N parts as one |
| `regr_stats.py <prefix> [parts]` | the report items of a regression |
| `window_load.py <load file> <from> <to>` | the load samples in a window, clean or spoiled |

Outputs stay in git-ignored folders: `.private/product-runs/<run id>` and the logs folder.
A-to-E (part `acc`) needs the stock images and the HIS folder named in local.config; the smoke parts and product
runs do not.

A full run split over N lanes (2026-11-29): `mklist.py ... --lanes N --times <last full run's result.json>` writes
`<out>-lane<k>.json` and `<out>-manifest.json`. The tests are balanced by their last wall time plus each test's share
of the run's boot and stop overhead, longest first, each to the lane with the least so far. The tests that bind a
fixed host port (T-B3-33: 1024, T-B8-19: 7250; the list in mklist.py, checked against the bench's code at each split:
a test that binds one and isn't listed stops the split) all go to the fixed-port lane (`--fixed-lane`, default 1).
Every other lane's list carries `"lane_no_fixed_ports": true`, and `prun.sh` then sets `G7250_NO_FIXED_PORTS=1`, so
only one runner per host offers those ports. Each lane runs its part with `full_gated.sh` in its own tree, with its
own `lane_port_base`: `multi_lane.sh --full` starts them as one job (run `mklist.py --lanes N` in every tree first, with
the same times file, so each tree has the same split with its own image paths). `full_cmp.py --merge` takes the N part runs and the manifest. It first checks that every test
is in exactly one part, that the parts make the full list, and that no fixed-port test skipped for want of its port;
any of these is "SPLIT ERROR" (exit 2). Then it gives the same items as for one run, plus each lane's crash reports,
folder, load and the lanes' overlap. `--out` writes the merged result.json. Checked without an emulator by
`tests/baseline/merge_check.py` (m1_smoke [2p]).

`G7250_MULTI_LANE_CMD` replaces a lane's command in `multi_lane.sh` (`bash lane/regr_gated.sh`, or with `--full`
`bash lane/full_gated.sh <image folder> <tb commit>`); `tests/baseline/multi_lane_check.py` uses it to check the logic
without an emulator. A counted run uses no replacement and nothing from `.private` in its path.

A counted run in two parts (2026-11-30, the operator's rule: rgate `--quiet host` only for the tests that measure
time). `timing_tests.json` names the timing tests, each with its group, the check and the clock: H (a time judged on
the host clock) and B (judged in emulated time, but what the bench sends is paced by host-clock loops). A check
judged in emulated time keeps its verdict under load, so the other tests of the rule's categories are soft. Group N (a
negative check whose window ran on the host clock, which a loaded host can pass falsely) was quiet against bench
56a7e9c and is soft since tb held those windows for radio time (f47e7bc, d8c45cc): the file lists it as moved_to_soft.
`mklist.py ... --part quiet` keeps only these tests (one job under `--quiet host`, one lane, `full_gated.sh`);
`--part soft` keeps every other test (one job under `--quiet soft`, `--lanes N` and `multi_lane.sh --full`). The
lists and the manifest carry `run_part` (the part and its rgate mode), `run_info.py` records it per run, and
`full_cmp.py` names the part and its mode and compares the earlier run over the part's own tests only: a test counts
only in its own part. A lane whose run-info names another part than the manifest is a SPLIT ERROR. Checked without an
emulator by `tests/baseline/part_split_check.py` (m1_smoke [2t]).

Spoiled tests (2026-12-01): in the quiet part, and in any run without a part, a test with a 1-min load sample over
30 in its window is spoiled and repeated alone (`full_gated.sh`, at most 2 more tries). In the soft part, whose tests
judge in emulated time, load alone spoils nothing (27 of 27 load-spoiled soft tests of fw-622f00c gave the same
verdict on their repeat): `spoiled_tests.py` spoils a soft test only on status error (a runner error, the wall cap,
the emulator died) or emulator crash reports, or when its verdict moved against the reference run in
`G7250_SPOIL_REF` and its window had load over 30; the other loaded tests are printed as LOADED, information only.
The lane gate at start holds for both parts. `tests/baseline/spoil_rule_check.py` (m1_smoke [2za]).

Every quiet part is printed beside the trial's --quiet host runs (2026-12-01): `quiet_watch.py <quiet run> --host
trial-host-1 trial-host-2 trial-host-3` gives T-A1-100's, T-B4-19's and T-B8-04's measured times next to the host runs'
median and maximum, and a FLAG (exit 1) for a value more than 10 % above the maximum: small jobs beside a --quiet
host run must not slow those tests. `tests/baseline/quiet_watch_check.py` (m1_smoke [2zf]).

## One emulated G7250 for a client (`serve.sh`, PLAN item 17)

`lane/serve.sh start <image folder> <name> [hours]` holds one boot of `<image folder>/g7250.elf` for a client
outside the bench (g7250ctl), not a counted run: `product_run.py` with `tests/servebench`, whose one test T-SERVE
calls no fixture and holds until `lane/serve.sh stop <name>` or the hours (default 8). It takes the port base
`G7250_SERVE_PORT_BASE` (default 32500; on m6cmini the lanes take 10000, 17500 and 25000), offers no fixed host
ports, and runs with the LAN's DHCP server off unless `G7250_SERVE_DHCP=1`. Every start boots on fresh flash. While
it holds, `.private/serve/<name>/interface.json` gives the radio's address, a local port per spec port, the broadcast
ports for 1024 and 7251 and the three host ranges (no control socket); `lane/serve.sh status <name>` prints it. Start
it in the background; it waits for the lane's gate first. `tests/baseline/serve_check.py` (m1_smoke [2s]) runs it with
the stand-in program on base 28250.
