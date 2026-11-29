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
`lane_port_base` (`G7250_LANE_PORT_BASE`), one of 10000, 17500, 25000, 32500 per lane on a host.

| Script | Use |
|---|---|
| `take_images.py <fw image folder> <name>` | copy fw's images flat into the product-image folder, every SHA256SUMS entry checked |
| `tb_extract.sh <tb commit>` | the bench at that commit into `.private/tb-<commit>` (from git) |
| `mklist.py <tb commit> <image folder> <out json> [ids...]` | the bench's emulator list with the image's package params |
| `prun.sh <image folder> <tb commit> <list> <run id>` | one product run, load sampled (no gate) |
| `diag_gated.sh <image folder> <tb commit> <full list> <prefix> <id>...` | each test alone, gated, spoiled tries repeated |
| `full_gated.sh <image folder> <tb commit> <full list> <run id>` | a full run, gated, spoiled tests repeated alone |
| `regr_gated.sh <prefix> [parts]` | the regression: parts `1 2 3 acc` (three M1 smokes, A-to-E) by default |
| `spoiled_tests.py <run id>` | the tests of a run with a 1-min sample over 30 in their window |
| `full_cmp.py <run> [earlier run]` | the report items of a full run |
| `regr_stats.py <prefix> [parts]` | the report items of a regression |
| `window_load.py <load file> <from> <to>` | the load samples in a window, clean or spoiled |

Outputs stay in git-ignored folders: `.private/product-runs/<run id>` and the logs folder.
A-to-E (part `acc`) needs the stock images and the HIS folder named in local.config; the smoke parts and product
runs do not.
