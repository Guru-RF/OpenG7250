# Tools

| Tool | What |
|---|---|
| `imgtool/` | seal, check, merge and package images (`g7250-imgtool`; run by `build.sh`) |
| `test_repro_guard.sh` | test of `build.sh --repro`'s guard in a throwaway clone: untracked files taken, tracked changes refused, a build stopped by TERM leaves no copy |
| `rf_path_fixture.py` | step 3b's 0.7 file into the fixture the measurement build's constants are tested against, and the constants to build in (`docs/radio-day-build.md` section 2) |
| `boundary_mut.py` | boundary mutation of a crate's thresholds, the stand-in for cargo-mutants |
| `test_boundary_mut.py` | host test of `boundary_mut.py`'s watch of a mutant's process tree (memory cap, time limit): `python3 tools/test_boundary_mut.py` |

## boundary_mut.py

Every `<`, `<=`, `>`, `>=` in a crate's non-test code is flipped at its boundary (`<` to `<=`, `<=`
to `<`, `>` to `>=`, `>=` to `>`). Every inclusive range `(a..=b)` gets two mutants: its upper bound
dropped, and its lower bound raised by 1. Each mutant is built and the crate's host tests are run,
one at a time. A mutant whose tests all pass **survives**: either no test sits at that boundary,
or the boundary changes nothing there (equivalent).

```sh
python3 tools/boundary_mut.py list safety            # the sites
python3 tools/boundary_mut.py run safety radio --out boundary.txt
python3 tools/boundary_mut.py run radio --features measurement --out boundary-m.txt
```

- `--features f` runs the tests with that cargo feature: a measurement build's code (feature
  `measurement`) is judged only by its own tests, so run safety and radio both ways; a mutant
  killed in either run is killed.
- **Never run it on a shared clone** (an rgate host's clone that other jobs check out): it
  changes source files while it runs, and another job's checkout of that clone fails on them.
  Run it in a clone or work tree of your own.
- It reads and writes only this tree. Each mutant is written into its source file and the file is
  put back before the next mutant, also when the run is stopped (SIGTERM, SIGINT, SIGHUP); the
  cargo and test processes of that mutant are killed with it. It refuses to run while `crates/`
  has uncommitted changes, so whatever a hard kill (SIGKILL) left is undone with
  `git checkout -- crates`.
- A mutant that makes a test hang counts as killed: each crate's unmutated run sets the limit, ten
  times its time and at least 60 s.
- A mutant whose cargo test process tree (cargo, rustc, the test binaries) goes above 4 GB resident
  is killed too, as `killed: memory`, and counts as killed: a mutated bound can make a test loop
  allocate without end (the 43 GB peak of the first S2 sweep). The run ends with its peak resident
  size, the mutant it was seen at, and the mutants that hit the cap. One mutant runs at a time, so
  an rgate job declares `--kind mutants --ram 6G`, with `CARGO_BUILD_JOBS=4` and
  `RUST_TEST_THREADS=4`.
- Test code is left alone: everything after a file's `#[cfg(test)]`, and `tests.rs` and `sim.rs`.
- Run it before a release on the safety, radio, store, update and proto crates. Every survivor
  should then either have a test at the value, one below and one above, or a stated reason why
  the boundary is equivalent. The state at r1.0 is in the commits that pinned them (f08d5cc for
  safety).
- Time: from a second (proto) to about 40 s (store, its power-cut tests) per mutant. A full run of
  the five crates takes about an hour: it is heavy work, so run it as one rgate job, for example
  `rgate job og7250 <repo> <commit> --cu 6 --ram 8G --time 70m -- sh -c 'cd product/firmware &&
  python3 tools/boundary_mut.py run radio store --out boundary.txt; cat boundary.txt'`.
