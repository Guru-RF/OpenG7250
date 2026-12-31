#!/bin/sh
# SPDX-License-Identifier: MIT
# Build, test, seal and check the G7250 main firmware. Output in out/ (not committed):
#   out/g7250-boot.elf      boot stage at 0x08020000 (with symbols)
#   out/g7250-app-a.elf     application linked for slot A, 0x08040000 (with symbols)
#   out/g7250-app-b.elf     application linked for slot B, 0x08080000 (with symbols)
#   out/g7250.elf           boot stage + slot A in one file, for a single-file loader (0034)
#   out/g7250-first-install.bin  boot stage, 0xFF to 0x08040000, slot A: the first install's flat
#                           file (0028 Decision 1); not proven on the radio (an F1 question)
#   out/*.bin               flat sealed images; out/SHA256SUMS
#   out/size.txt            flash and RAM per image against the budget (board/check-size.py)
#   out/BUILD.txt           how this image was built and how to rebuild it bit for bit
set -eu
here=$(cd "$(dirname "$0")" && pwd)
cd "$here"

# --repro: the same images bit for bit on any builder (README "Build"). The committed tree is
# copied (git archive) to g7250-build-<commit> under the temporary folder ($TMPDIR, else /tmp),
# built there with this build, its out/ brought back here, and the copy removed, also on failure.
# Where the copy is does not change the images: one workspace holds every crate, so cargo hashes
# them by their path inside it, and rustc writes the copy's path as the fixed name
# /g7250-build (--remap-path-prefix, in a cargo config at the copy's top). Only without tracked changes:
# the copy is of the commit, so a changed tracked file would not be in it. Untracked files (other
# jobs' logs in a shared clone) are not in the commit either, so they do not count.
# G7250_REPRO_DRY=1 stops after this check (tools/test_repro_guard.sh).
#
# --measurement-image (also G7250_MEASUREMENT_IMAGE=1; with or without --repro): besides out/,
# seal the measurement build (0105, 0123; never a release) for both slots in out-measurement/
# (slot B as for the release: the same build linked for slot B): the image checks of out/ on
# both, each refused by the product image check (its texts are on check-no-test-text.py's FORBID
# list), sealed and checked by g7250-imgtool as app-a and app-b, with their own BUILD.txt and
# SHA256SUMS (docs/radio-day-build.md section 4). No image with the boot stage and no update
# package: route (a1) of the spec's checklist 4.5 writes only the running slot's range over SWD.
# out/ and its SHA256SUMS stay the same with or without it.
#
# --emu-keys-image (also G7250_EMU_KEYS_IMAGE=1): besides out/, the emulator keying build (0129
# (a); never a release, never in out/ or its SHA256SUMS) for both slots in out-emu-keys/, with a
# merged boot-plus-slot-A ELF for the emulator, its own BUILD.txt (marker emu_keys_build: true)
# and its own sums file EMU-SHA256SUMS (spec b4b9290, Annex P "Emulator test builds"; never named
# as the release's): the image checks of out/ on both, each refused as a product image (TEST
# text) and for a first install (its header mark). Reproducible as out/ (--repro).
#
# --emu-ddc0-image (also G7250_EMU_DDC0_IMAGE=1): likewise the emulator DDC0 build (0134 (a); never
# a release, never in out/ or its SHA256SUMS) for both slots in out-emu-ddc0/, with a merged
# boot-plus-slot-A ELF, its own BUILD.txt (marker emu_ddc0_build: true) and its own sums file.
# --emu-keys-ddc0-image (also G7250_EMU_KEYS_DDC0_IMAGE=1): likewise the emulator keying and DDC0
# build (0142 Annex P addendum; never a release, never in out/ or its SHA256SUMS, never for a
# radio) for both slots in out-emu-keys-ddc0/, with a merged boot-plus-slot-A ELF, its own BUILD.txt
# (markers emu_keys_build: true and emu_ddc0_build: true) and its own sums file.
# --emu-keys-prf3-image (also G7250_EMU_KEYS_PRF3_IMAGE=1): likewise the emulator threshold-mode
# keying build (0150 (a), spec a2001de1; never a release, never in out/ or its SHA256SUMS, never for
# a radio, never with emu-ddc0): the keying build with its simulated P-RF-3 in mode 0, for both
# slots in out-emu-keys-prf3/, with a merged boot-plus-slot-A ELF, its own BUILD.txt (markers
# emu_keys_build: true, emu_keys_prf3_build: true, build_prf3: mode0:1000) and its own sums file.
# Each emulator folder names its sums file EMU-SHA256SUMS, never SHA256SUMS (Annex P "Emulator test
# builds", spec b4b9290), so it is never taken for the release's.
repro=0
for a in "$@"; do
  case "$a" in
    --repro) repro=1 ;;
    --measurement-image) G7250_MEASUREMENT_IMAGE=1 ;;
    --emu-keys-image) G7250_EMU_KEYS_IMAGE=1 ;;
    --emu-ddc0-image) G7250_EMU_DDC0_IMAGE=1 ;;
    --emu-keys-ddc0-image) G7250_EMU_KEYS_DDC0_IMAGE=1 ;;
    --emu-keys-prf3-image) G7250_EMU_KEYS_PRF3_IMAGE=1 ;;
    *) echo "build.sh: unknown argument $a (--repro, --measurement-image, --emu-keys-image, --emu-ddc0-image, --emu-keys-ddc0-image, --emu-keys-prf3-image)" >&2; exit 2 ;;
  esac
done
G7250_MEASUREMENT_IMAGE=${G7250_MEASUREMENT_IMAGE:-0}
export G7250_MEASUREMENT_IMAGE
G7250_EMU_KEYS_IMAGE=${G7250_EMU_KEYS_IMAGE:-0}
export G7250_EMU_KEYS_IMAGE
G7250_EMU_DDC0_IMAGE=${G7250_EMU_DDC0_IMAGE:-0}
export G7250_EMU_DDC0_IMAGE
G7250_EMU_KEYS_DDC0_IMAGE=${G7250_EMU_KEYS_DDC0_IMAGE:-0}
export G7250_EMU_KEYS_DDC0_IMAGE
G7250_EMU_KEYS_PRF3_IMAGE=${G7250_EMU_KEYS_PRF3_IMAGE:-0}
export G7250_EMU_KEYS_PRF3_IMAGE
if [ "$repro" = 1 ]; then
  if [ -n "$(git status --porcelain --untracked-files=no -- . 2>/dev/null)" ]; then
    echo "build.sh --repro builds the committed tree: commit or stash the changes to tracked files in $here first" >&2
    exit 1
  fi
  if [ "${G7250_REPRO_DRY:-0}" = 1 ]; then
    echo "== --repro: no tracked changes; would build $(git rev-parse --short=10 HEAD)"
    exit 0
  fi
  rev=$(git rev-parse --short=10 HEAD)
  top=$(git rev-parse --show-toplevel)
  prefix=$(git rev-parse --show-prefix)
  base=${TMPDIR:-/tmp}
  dir="${base%/}/g7250-build-$rev"
  rm -rf "$dir"
  mkdir -p "$dir"
  # The copy goes at the end, on failure, and when the build is stopped by a signal (a job's time
  # limit sends TERM first): sh runs the EXIT trap only on exit, so each signal exits through it.
  # Only a KILL leaves it, and the next --repro of the same commit removes it first (above).
  trap 'rm -rf "$dir"' EXIT
  trap 'exit 129' HUP
  trap 'exit 130' INT
  trap 'exit 143' TERM
  (cd "$top" && git archive --format=tar HEAD) | tar -x -f - -C "$dir"
  # The copy's path written as the fixed name in every board image (panic locations, debug
  # information), and the builder's cargo home (the registry crates' sources) as /cargo-home:
  # merged with the board's own rustflags (board/.cargo/config.toml), cargo joins the arrays of
  # its config files.
  mkdir -p "$dir/.cargo"
  printf '[target.thumbv7em-none-eabihf]\nrustflags = ["--remap-path-prefix=%s=/g7250-build", "--remap-path-prefix=%s=/cargo-home"]\n' "$dir" "${CARGO_HOME:-$HOME/.cargo}" > "$dir/.cargo/config.toml"
  # G7250_REPRO_HOLD=1 waits here, the copy made, until stopped (tools/test_repro_guard.sh: a
  # stopped build leaves no copy).
  if [ "${G7250_REPRO_HOLD:-0}" = 1 ]; then
    echo "== --repro: holding in $dir"
    while :; do sleep 1; done
  fi
  echo "== --repro: building $rev in $dir"
  # The copy has no .git: the revision comes from here.
  G7250_REV="$rev" G7250_REPRO=1 G7250_REPRO_PATH="/g7250-build/${prefix%/}" sh "$dir/${prefix}build.sh"
  rm -rf "$here/out" "$here/out-measurement" "$here/out-emu-keys" "$here/out-emu-ddc0" "$here/out-emu-keys-ddc0" "$here/out-emu-keys-prf3"
  cp -R "$dir/${prefix}out" "$here/out"
  echo "== --repro: out/ copied back to $here/out"
  if [ "$G7250_MEASUREMENT_IMAGE" = 1 ]; then
    cp -R "$dir/${prefix}out-measurement" "$here/out-measurement"
    echo "== --repro: out-measurement/ copied back to $here/out-measurement"
  fi
  if [ "$G7250_EMU_KEYS_IMAGE" = 1 ]; then
    cp -R "$dir/${prefix}out-emu-keys" "$here/out-emu-keys"
    echo "== --repro: out-emu-keys/ copied back to $here/out-emu-keys"
  fi
  if [ "$G7250_EMU_DDC0_IMAGE" = 1 ]; then
    cp -R "$dir/${prefix}out-emu-ddc0" "$here/out-emu-ddc0"
    echo "== --repro: out-emu-ddc0/ copied back to $here/out-emu-ddc0"
  fi
  if [ "$G7250_EMU_KEYS_DDC0_IMAGE" = 1 ]; then
    cp -R "$dir/${prefix}out-emu-keys-ddc0" "$here/out-emu-keys-ddc0"
    echo "== --repro: out-emu-keys-ddc0/ copied back to $here/out-emu-keys-ddc0"
  fi
  if [ "$G7250_EMU_KEYS_PRF3_IMAGE" = 1 ]; then
    cp -R "$dir/${prefix}out-emu-keys-prf3" "$here/out-emu-keys-prf3"
    echo "== --repro: out-emu-keys-prf3/ copied back to $here/out-emu-keys-prf3"
  fi
  exit 0
fi
out="$here/out"
# A fresh out/ each build: the folder holds only this build's files, which SHA256SUMS lists
# (no leftover of an earlier build, such as an old g7250-store-map.txt).
rm -rf "$out"
mkdir -p "$out"

echo "== host tests"
cargo test --quiet
# The measurement build (0105; never a release) has code and tests of its own behind the cargo
# feature `measurement`, which no image of out/ sets: test them here, so a change cannot break
# them unseen.
echo "== host tests of the measurement build (0105)"
cargo test --quiet -p g7250-safety --features measurement
cargo test --quiet -p g7250-radio --features measurement
# The emulator keying build (0129 (a); never a release, nothing of it in out/) likewise: its
# simulated values and its tests behind the feature `emu-keys` (fw-m2's review of 84f3e0ba, T1).
echo "== host tests of the emulator keying build (0129 (a))"
cargo test --quiet -p g7250-safety --features emu-keys
cargo test --quiet -p g7250-radio --features emu-keys
# The emulator DDC0 build (0134 (a); never a release, nothing of it in out/) likewise: its bus-path
# identity check behind the safety crate's emulator-fpga-bus.
echo "== host tests of the emulator DDC0 build (0134 (a))"
cargo test --quiet -p g7250-safety --features emulator-fpga-bus
# The emulator keying and DDC0 build (0142 Annex P; never a release, nothing of it in out/): both
# features together, and record ddc0_keyed_max 48 behind the radio crate's emu-keys-ddc0.
echo "== host tests of the emulator threshold-mode keying build (0150 (a))"
cargo test --quiet -p g7250-radio --features prf3-mode0
echo "== host tests of the emulator keying and DDC0 build (0142 Annex P)"
cargo test --quiet -p g7250-safety --features emu-keys,emulator-fpga-bus
cargo test --quiet -p g7250-radio --features emu-keys-ddc0

# One revision for every image of this build; the build scripts rerun when it changes.
if [ -z "${G7250_REV:-}" ]; then
  G7250_REV=$(git rev-parse --short=10 HEAD 2>/dev/null || echo unknown)
  if [ -n "$(git status --porcelain -- . 2>/dev/null)" ]; then G7250_REV="$G7250_REV-dirty"; fi
fi
export G7250_REV
echo "== revision $G7250_REV"
# The images are the same bit for bit only from the same absolute path (Cargo derives the crates'
# symbol hashes from it; README "Build"): the path goes into the report.
echo "== built in $here"

echo "== target build"
# The board's target folder: the workspace root's is the default since the board crates joined
# the one workspace (README "Build"); every path below names board/target.
(cd board && cargo build --release -p g7250-boot -p g7250-app --target-dir target)
(cd board && cargo build --release -p g7250-app --features slot-b --target-dir target/slot-b)
rel=board/target/thumbv7em-none-eabihf/release
relb=board/target/slot-b/thumbv7em-none-eabihf/release
cp "$rel/g7250-boot" "$out/g7250-boot.elf"
cp "$rel/g7250-app" "$out/g7250-app-a.elf"
cp "$relb/g7250-app" "$out/g7250-app-b.elf"

echo "== flash erase and program run from RAM"
sh board/check-ramfunc.sh "$out/g7250-boot.elf"
sh board/check-ramfunc.sh "$out/g7250-app-a.elf"
sh board/check-ramfunc.sh "$out/g7250-app-b.elf"
# The flash wait loop's poll against MIN_POLL_CYCLES, the stopped counter's bound (gate 596 N1).
python3 board/check-flash-poll.py crates/safety/src/flash_wait.rs "$out/g7250-boot.elf" "$out/g7250-app-a.elf" "$out/g7250-app-b.elf"

echo "== fault-tolerant flash read: nothing leaves the FAULTMASK window (R0)"
python3 board/check-faultmask.py "$out/g7250-boot.elf" "$out/g7250-app-a.elf" "$out/g7250-app-b.elf"
# No WFI or WFE inside a handler: every DL1 span is counted with the core clock running (gate's add (2)).
python3 board/check-no-sleep-in-handler.py "$out/g7250-app-a.elf" "$out/g7250-app-b.elf"
# The section compare for an install of a comment-only commit (gate 607): its host tests'
# summary, and the script's own output on this build's application images, each against
# itself (every section equal), both in the build log (gate 610 N1).
python3 board/test_compare_sections.py
python3 board/compare-sections.py "$out/g7250-app-a.elf" "$out/g7250-app-a.elf" "$out/g7250-app-b.elf" "$out/g7250-app-b.elf"

echo "== RAM kept over a reset: one address in every image (0068, A3.5)"
python3 board/check-kept-ram.py "$out/g7250-boot.elf" "$out/g7250-app-a.elf" "$out/g7250-app-b.elf"

echo "== the stack holds the deepest call chain (a task's future is built on the stack at its spawn)"
python3 board/check-stack.py "$out/g7250-boot.elf" "$out/g7250-app-a.elf" "$out/g7250-app-b.elf"

echo "== the DDC0 ring in DTCM, out of the AXI RAM of the stack (2048 samples of 6 bytes, ddc::RING_SAMPLES)"
python3 board/check-dtcm.py 12288 "$out/g7250-app-a.elf" "$out/g7250-app-b.elf"

echo "== every fault vector to the handler of A3.6 \"Unexpected stop of the firmware\" (0075)"
python3 board/check-fault-vectors.py "$out/g7250-boot.elf" "$out/g7250-app-a.elf" "$out/g7250-app-b.elf"

echo "== safe state within 20 us of the boot stage's first instruction and of a fault (0045, 0075)"
python3 board/check-safe-margin.py --reset "$out/g7250-boot.elf" --fault "$out/g7250-boot.elf" "$out/g7250-app-a.elf" "$out/g7250-app-b.elf"

echo "== no test text in the product images (test builds mark theirs with \"TEST \")"
python3 board/check-no-test-text.py "$out/g7250-boot.elf" "$out/g7250-app-a.elf" "$out/g7250-app-b.elf" --sources board/app/src board/common/src board/boot/src crates

echo "== seal and check"
tool="cargo run --quiet -p g7250-imgtool --"
$tool seal boot "$out/g7250-boot.elf" --bin "$out/g7250-boot.bin"
$tool seal app-a "$out/g7250-app-a.elf" --bin "$out/g7250-app-a.bin"
$tool seal app-b "$out/g7250-app-b.elf" --bin "$out/g7250-app-b.bin"
$tool check boot "$out/g7250-boot.elf"
$tool check app-a "$out/g7250-app-a.elf"
$tool check app-b "$out/g7250-app-b.elf"
$tool merge "$out/g7250.elf" "$out/g7250-boot.elf" "$out/g7250-app-a.elf"
# The first-install file (0028 Decision 1): boot stage from 0x08020000, 0xFF to 0x08040000,
# then slot A, in the factory image's layout ([HIS] HIS 15). Not proven on the radio: whether the
# vendor path takes this form is an F1 question. On no radio without ON8ST's go at the first
# install (BUILD.txt says so).
$tool first-install "$out/g7250-first-install.bin" "$out/g7250-boot.bin" "$out/g7250-app-a.bin"
# The tool refuses a test or measurement image; the product image check runs on the file too.
python3 board/check-no-test-text.py "$out/g7250-first-install.bin"
# Update packages, one per slot (A1.8; 0043): Table M-4 header, then the sealed image.
# Named g7250-<version>-slot-<a|b>.g7pk (0071); out/ starts empty, so no earlier one is left.
# Each package's name as the tool that wrote it prints it ("<dir>/<name>: package, ..."), for the
# explicit list of release files below (SHA256SUMS; no glob takes a stray file in).
# The tool's own lines stay in the build log (fw-m2's R2 on b190eb39).
said_a=$($tool package app-a "$out/g7250-app-a.bin" "$out")
echo "$said_a"
said_b=$($tool package app-b "$out/g7250-app-b.bin" "$out")
echo "$said_b"
pkg_a=$(echo "$said_a" | sed -n 's#^.*/\(g7250-[0-9.]*-slot-a\.g7pk\): package,.*$#\1#p')
pkg_b=$(echo "$said_b" | sed -n 's#^.*/\(g7250-[0-9.]*-slot-b\.g7pk\): package,.*$#\1#p')
if [ -z "$pkg_a" ] || [ -z "$pkg_b" ] || [ ! -f "$out/$pkg_a" ] || [ ! -f "$out/$pkg_b" ]; then
  echo "g7250-imgtool package: no package name read back (slot A '$pkg_a', slot B '$pkg_b')" >&2
  exit 1
fi
echo "packages: $pkg_a, $pkg_b"
# The store map of this build, next to its packages (0104 point 1): for the
# emulator's fixtures only; the radio never reads it.
cargo run --quiet -p g7250-store --example store_map > "$out/g7250-store-map.txt"

echo "== test build: compaction at every start (emulator only)"
(cd board && cargo build --release -p g7250-app --features test-compact-at-start --target-dir target/test-compact)
mkdir -p "$out/test"
cp board/target/test-compact/thumbv7em-none-eabihf/release/g7250-app "$out/test/g7250-app-a-compact.elf"
sh board/check-ramfunc.sh "$out/test/g7250-app-a-compact.elf"
python3 board/check-no-test-text.py "$out/g7250-app-a.elf" --expect "$out/test/g7250-app-a-compact.elf"
$tool seal app-a "$out/test/g7250-app-a-compact.elf"
$tool merge "$out/test/g7250-compact.elf" "$out/g7250-boot.elf" "$out/test/g7250-app-a-compact.elf"

echo "== switch-back build: each DUC I&Q datagram read, then handled, no overlap (item 3; gate review 172; docs/ddc0-bring-up.md section 8)"
(cd board && cargo build --release -p g7250-app --features duc-read-blocking --target-dir target/duc-blocking)
cp board/target/duc-blocking/thumbv7em-none-eabihf/release/g7250-app "$out/test/g7250-app-a-duc-blocking.elf"
sh board/check-ramfunc.sh "$out/test/g7250-app-a-duc-blocking.elf"
$tool seal app-a "$out/test/g7250-app-a-duc-blocking.elf"
$tool merge "$out/test/g7250-duc-blocking.elf" "$out/g7250-boot.elf" "$out/test/g7250-app-a-duc-blocking.elf"

echo "== test build: store filled at start, 6 words left (emulator only; T-A1-04, T-A1-16)"
(cd board && cargo build --release -p g7250-app --features test-fill-store --target-dir target/test-fill)
cp board/target/test-fill/thumbv7em-none-eabihf/release/g7250-app "$out/test/g7250-app-a-fill.elf"
sh board/check-ramfunc.sh "$out/test/g7250-app-a-fill.elf"
$tool seal app-a "$out/test/g7250-app-a-fill.elf"
$tool merge "$out/test/g7250-fill.elf" "$out/g7250-boot.elf" "$out/test/g7250-app-a-fill.elf"
python3 board/check-no-test-text.py "$out/g7250-app-a.elf" --expect "$out/test/g7250-app-a-fill.elf"

echo "== check build: the emulator keying build (0129 (a); never a release, nothing of it in out/)"
# Simulated board values and pin facts; keys only with the emulator's identity present. Built as
# a check only, in its own target dir; no image of it goes into out/ or SHA256SUMS.
(cd board && cargo build --release -p g7250-app --features emu-keys --target-dir target/emu-keys)
# Its image carries the TEST mark and its start line (0129 (a) item 2), and its header marks it a
# test image: the product text check refuses it, and the first-install tool refuses it for its
# header mark. Sealed in its own target dir; nothing of it goes into out/.
ek=board/target/emu-keys/thumbv7em-none-eabihf/release/g7250-app
python3 board/check-no-test-text.py "$out/g7250-app-a.elf" --expect "$ek"
$tool seal app-a "$ek" --bin "$ek.bin"
if $tool first-install "$ek.fi" "$out/g7250-boot.bin" "$ek.bin" > "$ek.fi.txt" 2>&1; then
  echo "the first-install tool takes the test-marked image" >&2
  exit 1
fi
if ! grep -q "marks it a test image" "$ek.fi.txt"; then
  cat "$ek.fi.txt" >&2
  echo "the first-install tool refused the test-marked image for another reason than its header mark" >&2
  exit 1
fi
rm -f "$ek.fi" "$ek.fi.txt"
echo "emu-keys: its image is marked a test image and refused for a first install, as expected"
eout="$here/out-emu-keys"
rm -rf "$eout"
if [ "$G7250_EMU_KEYS_IMAGE" = 1 ]; then
  echo "== emulator keying images (0129 (a); never a release): out-emu-keys/, both slots"
  mkdir -p "$eout"
  (cd board && cargo build --release -p g7250-app --features emu-keys,slot-b --target-dir target/emu-keys-slot-b)
  na=g7250-app-a-emu-keys
  nb=g7250-app-b-emu-keys
  ea="$eout/$na.elf"
  eb="$eout/$nb.elf"
  cp "$ek" "$ea"
  cp board/target/emu-keys-slot-b/thumbv7em-none-eabihf/release/g7250-app "$eb"
  cp "$out/g7250-boot.elf" "$eout/g7250-boot.elf"
  sh board/check-ramfunc.sh "$ea"
  sh board/check-ramfunc.sh "$eb"
  python3 board/check-faultmask.py "$eout/g7250-boot.elf" "$ea" "$eb"
  python3 board/check-no-sleep-in-handler.py "$ea" "$eb"
  python3 board/check-kept-ram.py "$eout/g7250-boot.elf" "$ea" "$eb"
  python3 board/check-stack.py "$eout/g7250-boot.elf" "$ea" "$eb"
  python3 board/check-dtcm.py 12288 "$ea" "$eb"
  python3 board/check-fault-vectors.py "$eout/g7250-boot.elf" "$ea" "$eb"
  python3 board/check-safe-margin.py --reset "$eout/g7250-boot.elf" --fault "$eout/g7250-boot.elf" "$ea" "$eb"
  # The product check refuses each (the TEST mark and "emu-keys build:"): never taken for a
  # product image.
  for m in "$ea" "$eb"; do
    if python3 board/check-no-test-text.py "$m" > "$eout/no-test-text.txt" 2>&1; then
      echo "$m: the product image check takes the emulator keying image" >&2
      exit 1
    fi
    echo "check-no-test-text: $(basename "$m") is refused as a product image, as expected"
  done
  rm -f "$eout/no-test-text.txt"
  $tool seal app-a "$ea" --bin "$eout/$na.bin"
  $tool seal app-b "$eb" --bin "$eout/$nb.bin"
  $tool check app-a "$ea"
  $tool check app-b "$eb"
  # Boot stage plus slot A, for the emulator (as test/g7250-compact.elf); its name is the
  # coordinator's (10 Dec): no product-side file carries the emulator repository's name.
  nm=merged-emu-keys
  $tool merge "$eout/$nm.elf" "$eout/g7250-boot.elf" "$ea"
  (cd "$eout" && python3 "$here/board/check-size.py" boot g7250-boot.elf app "$na.elf" app "$nb.elf" > size.txt) || { cat "$eout/size.txt"; exit 1; }
  cat "$eout/size.txt"
  {
    echo "G7250 EMULATOR KEYING images (0129 (a)): never a release, never on a radio. Simulated board"
    echo "values (the reference model's, tb/v1.1 7e7ea26) and pin facts; key only with the emulator's"
    echo "identity present; the header marks them test images, which the boot stage, the update path and"
    echo "the first-install tool refuse off the emulator."
    echo "emu_keys_build: true"
    # The build's board P-RF-3 (A1.9), for the emulator's endpoint (emu, 13 Dec): mode 1, guard
    # time t_rf_off 30 ms (calset.rs values::simulated::P_RF_3; held to it by a host test).
    echo "build_prf3: mode1"
    # Whether the build holds a board P-PWR-2 (calset.rs values::BUILD_P_PWR_2; tb B6): only the
    # emulator keying builds, the reference model's (values::simulated::P_PWR_2).
    echo "build_pwr2: true"
    echo "revision:  $G7250_REV"
    echo "built in:  ${G7250_REPRO_PATH:-$here}"
    echo "repro:     $(if [ "${G7250_REPRO:-0}" = 1 ]; then echo "yes (build.sh --repro with the image option)"; else echo "no (built where the tree was; another path gives other sums)"; fi)"
    echo "toolchain: $(rustc -V 2>/dev/null) / $(cargo -V 2>/dev/null)"
  } > "$eout/BUILD.txt"
  if ! grep -qx "emu_keys_build: true" "$eout/BUILD.txt"; then
    echo "$eout/BUILD.txt: no marker" >&2
    exit 1
  fi
  # The build's board P-RF-3 line in its own folder (fw-m2's T2 on f5c1b683).
  if ! grep -qx "build_prf3: mode1" "$eout/BUILD.txt"; then
    echo "$eout/BUILD.txt: not build_prf3: mode1" >&2
    exit 1
  fi
  if ! grep -qx "build_pwr2: true" "$eout/BUILD.txt"; then
    echo "$eout/BUILD.txt: not build_pwr2: true" >&2
    exit 1
  fi
  (cd "$eout" && shasum -a 256 BUILD.txt size.txt g7250-boot.elf "$nm.elf" "$na.elf" "$na.bin" "$nb.elf" "$nb.bin" > EMU-SHA256SUMS)
fi

echo "== check build: the emulator threshold-mode keying build (0150 (a); never a release, nothing of it in out/)"
# The keying build with its simulated P-RF-3 in mode 0 (calset.rs values::simulated::P_RF_3 under
# prf3-mode0); every other value and guard the keying build's; never with emu-ddc0 (main.rs).
(cd board && cargo build --release -p g7250-app --features emu-keys-prf3-mode0 --target-dir target/emu-keys-prf3)
tmk=board/target/emu-keys-prf3/thumbv7em-none-eabihf/release/g7250-app
python3 board/check-no-test-text.py "$out/g7250-app-a.elf" --expect "$tmk"
$tool seal app-a "$tmk" --bin "$tmk.bin"
if $tool first-install "$tmk.fi" "$out/g7250-boot.bin" "$tmk.bin" > "$tmk.fi.txt" 2>&1; then
  echo "the first-install tool takes the threshold-mode keying image" >&2
  exit 1
fi
if ! grep -q "marks it a test image" "$tmk.fi.txt"; then
  cat "$tmk.fi.txt" >&2
  echo "the first-install tool refused the threshold-mode keying image for another reason than its header mark" >&2
  exit 1
fi
rm -f "$tmk.fi" "$tmk.fi.txt"
tmout="$here/out-emu-keys-prf3"
rm -rf "$tmout"
if [ "$G7250_EMU_KEYS_PRF3_IMAGE" = 1 ]; then
  echo "== emulator threshold-mode keying images (0150 (a); never a release): out-emu-keys-prf3/, both slots"
  mkdir -p "$tmout"
  (cd board && cargo build --release -p g7250-app --features emu-keys-prf3-mode0,slot-b --target-dir target/emu-keys-prf3-slot-b)
  tmna=g7250-app-a-emu-keys-prf3
  tmnb=g7250-app-b-emu-keys-prf3
  tma="$tmout/$tmna.elf"
  tmb="$tmout/$tmnb.elf"
  cp "$tmk" "$tma"
  cp board/target/emu-keys-prf3-slot-b/thumbv7em-none-eabihf/release/g7250-app "$tmb"
  cp "$out/g7250-boot.elf" "$tmout/g7250-boot.elf"
  sh board/check-ramfunc.sh "$tma"
  sh board/check-ramfunc.sh "$tmb"
  python3 board/check-faultmask.py "$tmout/g7250-boot.elf" "$tma" "$tmb"
  python3 board/check-no-sleep-in-handler.py "$tma" "$tmb"
  python3 board/check-kept-ram.py "$tmout/g7250-boot.elf" "$tma" "$tmb"
  python3 board/check-stack.py "$tmout/g7250-boot.elf" "$tma" "$tmb"
  python3 board/check-dtcm.py 12288 "$tma" "$tmb"
  python3 board/check-fault-vectors.py "$tmout/g7250-boot.elf" "$tma" "$tmb"
  python3 board/check-safe-margin.py --reset "$tmout/g7250-boot.elf" --fault "$tmout/g7250-boot.elf" "$tma" "$tmb"
  # The product check refuses each (the TEST mark and "emu-keys build:").
  for m in "$tma" "$tmb"; do
    if python3 board/check-no-test-text.py "$m" > "$tmout/no-test-text.txt" 2>&1; then
      echo "$m: the product image check takes the threshold-mode keying image" >&2
      exit 1
    fi
    echo "check-no-test-text: $(basename "$m") is refused as a product image, as expected"
  done
  rm -f "$tmout/no-test-text.txt"
  $tool seal app-a "$tma" --bin "$tmout/$tmna.bin"
  $tool seal app-b "$tmb" --bin "$tmout/$tmnb.bin"
  $tool check app-a "$tma"
  $tool check app-b "$tmb"
  tmnm=merged-emu-keys-prf3
  $tool merge "$tmout/$tmnm.elf" "$tmout/g7250-boot.elf" "$tma"
  (cd "$tmout" && python3 "$here/board/check-size.py" boot g7250-boot.elf app "$tmna.elf" app "$tmnb.elf" > size.txt) || { cat "$tmout/size.txt"; exit 1; }
  cat "$tmout/size.txt"
  {
    echo "G7250 EMULATOR THRESHOLD-MODE KEYING images (0150 (a)): never a release, never on a radio. The"
    echo "keying build's simulated board values and pin facts, but P-RF-3 in mode 0 (P_rf_off 1000 mW,"
    echo "t_rf_off 30 ms; the reference model's, tb ab3a304b); key only with the emulator's identity"
    echo "present; the header marks them test images, which the boot stage, the update path and the"
    echo "first-install tool refuse off the emulator."
    echo "emu_keys_build: true"
    echo "emu_keys_prf3_build: true"
    # The build's board P-RF-3 (A1.9): mode 0 with its P_rf_off in mW (calset.rs; host-tested).
    echo "build_prf3: mode0:1000"
    # Whether the build holds a board P-PWR-2 (calset.rs values::BUILD_P_PWR_2; tb B6): only the
    # emulator keying builds, the reference model's (values::simulated::P_PWR_2).
    echo "build_pwr2: true"
    echo "revision:  $G7250_REV"
    echo "built in:  ${G7250_REPRO_PATH:-$here}"
    echo "repro:     $(if [ "${G7250_REPRO:-0}" = 1 ]; then echo "yes (build.sh --repro with the image option)"; else echo "no (built where the tree was; another path gives other sums)"; fi)"
    echo "toolchain: $(rustc -V 2>/dev/null) / $(cargo -V 2>/dev/null)"
  } > "$tmout/BUILD.txt"
  for mk in "emu_keys_build: true" "emu_keys_prf3_build: true"; do
    if ! grep -qx "$mk" "$tmout/BUILD.txt"; then
      echo "$tmout/BUILD.txt: no $mk marker" >&2
      exit 1
    fi
  done
  if ! grep -qx "build_prf3: mode0:1000" "$tmout/BUILD.txt"; then
    echo "$tmout/BUILD.txt: not build_prf3: mode0:1000" >&2
    exit 1
  fi
  if ! grep -qx "build_pwr2: true" "$tmout/BUILD.txt"; then
    echo "$tmout/BUILD.txt: not build_pwr2: true" >&2
    exit 1
  fi
  (cd "$tmout" && shasum -a 256 BUILD.txt size.txt g7250-boot.elf "$tmnm.elf" "$tmna.elf" "$tmna.bin" "$tmnb.elf" "$tmnb.bin" > EMU-SHA256SUMS)
fi

echo "== check build: the emulator DDC0 build (0134 (a); never a release, nothing of it in out/)"
# The emulator bus permit only while the emulator's identity is present, read in the bus path; the
# FPGA DUC closed. Built as a check in its own target dir; no image of it goes into out/ or
# SHA256SUMS. As emu-keys: the TEST mark and its start line, and a header that marks it a test
# image, so the product text check and the first-install tool refuse it.
(cd board && cargo build --release -p g7250-app --features emu-ddc0 --target-dir target/emu-ddc0)
ed=board/target/emu-ddc0/thumbv7em-none-eabihf/release/g7250-app
python3 board/check-no-test-text.py "$out/g7250-app-a.elf" --expect "$ed"
$tool seal app-a "$ed" --bin "$ed.bin"
if $tool first-install "$ed.fi" "$out/g7250-boot.bin" "$ed.bin" > "$ed.fi.txt" 2>&1; then
  echo "the first-install tool takes the emu-ddc0 image" >&2
  exit 1
fi
if ! grep -q "marks it a test image" "$ed.fi.txt"; then
  cat "$ed.fi.txt" >&2
  echo "the first-install tool refused the emu-ddc0 image for another reason than its header mark" >&2
  exit 1
fi
rm -f "$ed.fi" "$ed.fi.txt"
echo "emu-ddc0: its image is marked a test image and refused for a first install, as expected"
dout="$here/out-emu-ddc0"
rm -rf "$dout"
if [ "$G7250_EMU_DDC0_IMAGE" = 1 ]; then
  echo "== emulator DDC0 images (0134 (a); never a release): out-emu-ddc0/, both slots"
  mkdir -p "$dout"
  (cd board && cargo build --release -p g7250-app --features emu-ddc0,slot-b --target-dir target/emu-ddc0-slot-b)
  da=g7250-app-a-emu-ddc0
  db=g7250-app-b-emu-ddc0
  dea="$dout/$da.elf"
  deb="$dout/$db.elf"
  cp "$ed" "$dea"
  cp board/target/emu-ddc0-slot-b/thumbv7em-none-eabihf/release/g7250-app "$deb"
  cp "$out/g7250-boot.elf" "$dout/g7250-boot.elf"
  sh board/check-ramfunc.sh "$dea"
  sh board/check-ramfunc.sh "$deb"
  python3 board/check-faultmask.py "$dout/g7250-boot.elf" "$dea" "$deb"
  python3 board/check-no-sleep-in-handler.py "$dea" "$deb"
  python3 board/check-kept-ram.py "$dout/g7250-boot.elf" "$dea" "$deb"
  python3 board/check-stack.py "$dout/g7250-boot.elf" "$dea" "$deb"
  python3 board/check-dtcm.py 12288 "$dea" "$deb"
  python3 board/check-fault-vectors.py "$dout/g7250-boot.elf" "$dea" "$deb"
  python3 board/check-safe-margin.py --reset "$dout/g7250-boot.elf" --fault "$dout/g7250-boot.elf" "$dea" "$deb"
  # The product check refuses each (the TEST mark and "emu-ddc0 build:").
  for m in "$dea" "$deb"; do
    if python3 board/check-no-test-text.py "$m" > "$dout/no-test-text.txt" 2>&1; then
      echo "$m: the product image check takes the emulator DDC0 image" >&2
      exit 1
    fi
    echo "check-no-test-text: $(basename "$m") is refused as a product image, as expected"
  done
  rm -f "$dout/no-test-text.txt"
  $tool seal app-a "$dea" --bin "$dout/$da.bin"
  $tool seal app-b "$deb" --bin "$dout/$db.bin"
  $tool check app-a "$dea"
  $tool check app-b "$deb"
  # Boot stage plus slot A, for the emulator.
  $tool merge "$dout/merged-emu-ddc0.elf" "$dout/g7250-boot.elf" "$dea"
  (cd "$dout" && python3 "$here/board/check-size.py" boot g7250-boot.elf app "$da.elf" app "$db.elf" > size.txt) || { cat "$dout/size.txt"; exit 1; }
  cat "$dout/size.txt"
  {
    echo "G7250 EMULATOR DDC0 images (0134 (a)): never a release, never on a radio. The emulator bus"
    echo "permit and a simulated P-RX-2 from the cleared HIS 80 and the emulator model's behaviour"
    echo "(gate review 36; 0134 H1 to H6), never the radio's; the bus gate opens only with the"
    echo "emulator's identity present; the FPGA DUC closed; the header marks them test images, which"
    echo "the boot stage, the update path and the first-install tool refuse off the emulator."
    echo "emu_ddc0_build: true"
    # No board P-RF-3 in this build (calset.rs values::BUILD_P_RF_3 is None): no key.
    echo "build_prf3: none"
    # Whether the build holds a board P-PWR-2 (calset.rs values::BUILD_P_PWR_2 is None; tb B6).
    echo "build_pwr2: false"
    echo "revision:  $G7250_REV"
    echo "built in:  ${G7250_REPRO_PATH:-$here}"
    echo "repro:     $(if [ "${G7250_REPRO:-0}" = 1 ]; then echo "yes (build.sh --repro with the image option)"; else echo "no (built where the tree was; another path gives other sums)"; fi)"
    echo "toolchain: $(rustc -V 2>/dev/null) / $(cargo -V 2>/dev/null)"
  } > "$dout/BUILD.txt"
  if ! grep -qx "emu_ddc0_build: true" "$dout/BUILD.txt"; then
    echo "$dout/BUILD.txt: no marker" >&2
    exit 1
  fi
  # The build's board P-RF-3 line in its own folder (fw-m2's T2 on f5c1b683).
  if ! grep -qx "build_prf3: none" "$dout/BUILD.txt"; then
    echo "$dout/BUILD.txt: not build_prf3: none" >&2
    exit 1
  fi
  if ! grep -qx "build_pwr2: false" "$dout/BUILD.txt"; then
    echo "$dout/BUILD.txt: not build_pwr2: false" >&2
    exit 1
  fi
  (cd "$dout" && shasum -a 256 BUILD.txt size.txt g7250-boot.elf merged-emu-ddc0.elf "$da.elf" "$da.bin" "$db.elf" "$db.bin" > EMU-SHA256SUMS)
fi

echo "== check build: the emulator keying and DDC0 build (0142 Annex P; never a release, nothing of it in out/)"
# Both emulator builds in one image, each guard in its own path (the key path, the bus path), and
# record ddc0_keyed_max 48 as its value under test (spec ad70470b). Built as a check in its own
# target dir; no image of it goes into out/ or SHA256SUMS. The TEST mark and its start lines, and
# a header that marks it a test image: the product text check and the first-install tool refuse it.
(cd board && cargo build --release -p g7250-app --features emu-keys-ddc0 --target-dir target/emu-keys-ddc0)
xk=board/target/emu-keys-ddc0/thumbv7em-none-eabihf/release/g7250-app
python3 board/check-no-test-text.py "$out/g7250-app-a.elf" --expect "$xk"
$tool seal app-a "$xk" --bin "$xk.bin"
if $tool first-install "$xk.fi" "$out/g7250-boot.bin" "$xk.bin" > "$xk.fi.txt" 2>&1; then
  echo "the first-install tool takes the emulator keying and DDC0 image" >&2
  exit 1
fi
if ! grep -q "marks it a test image" "$xk.fi.txt"; then
  cat "$xk.fi.txt" >&2
  echo "the first-install tool refused the emulator keying and DDC0 image for another reason than its header mark" >&2
  exit 1
fi
rm -f "$xk.fi" "$xk.fi.txt"
echo "emulator keying and DDC0: its image is marked a test image and refused for a first install, as expected"
xout="$here/out-emu-keys-ddc0"
rm -rf "$xout"
if [ "$G7250_EMU_KEYS_DDC0_IMAGE" = 1 ]; then
  echo "== emulator keying and DDC0 images (0142 Annex P; never a release, never for a radio): out-emu-keys-ddc0/, both slots"
  mkdir -p "$xout"
  (cd board && cargo build --release -p g7250-app --features emu-keys-ddc0,slot-b --target-dir target/emu-keys-ddc0-slot-b)
  xna=g7250-app-a-emu-keys-ddc0
  xnb=g7250-app-b-emu-keys-ddc0
  xa="$xout/$xna.elf"
  xb="$xout/$xnb.elf"
  cp "$xk" "$xa"
  cp board/target/emu-keys-ddc0-slot-b/thumbv7em-none-eabihf/release/g7250-app "$xb"
  cp "$out/g7250-boot.elf" "$xout/g7250-boot.elf"
  sh board/check-ramfunc.sh "$xa"
  sh board/check-ramfunc.sh "$xb"
  python3 board/check-faultmask.py "$xout/g7250-boot.elf" "$xa" "$xb"
  python3 board/check-no-sleep-in-handler.py "$xa" "$xb"
  python3 board/check-kept-ram.py "$xout/g7250-boot.elf" "$xa" "$xb"
  python3 board/check-stack.py "$xout/g7250-boot.elf" "$xa" "$xb"
  python3 board/check-dtcm.py 12288 "$xa" "$xb"
  python3 board/check-fault-vectors.py "$xout/g7250-boot.elf" "$xa" "$xb"
  python3 board/check-safe-margin.py --reset "$xout/g7250-boot.elf" --fault "$xout/g7250-boot.elf" "$xa" "$xb"
  # The product check refuses each (the TEST mark and its start lines).
  for m in "$xa" "$xb"; do
    if python3 board/check-no-test-text.py "$m" > "$xout/no-test-text.txt" 2>&1; then
      echo "$m: the product image check takes the emulator keying and DDC0 image" >&2
      exit 1
    fi
    echo "check-no-test-text: $(basename "$m") is refused as a product image, as expected"
  done
  rm -f "$xout/no-test-text.txt"
  $tool seal app-a "$xa" --bin "$xout/$xna.bin"
  $tool seal app-b "$xb" --bin "$xout/$xnb.bin"
  $tool check app-a "$xa"
  $tool check app-b "$xb"
  # Boot stage plus slot A, for the emulator.
  xm=merged-emu-keys-ddc0
  $tool merge "$xout/$xm.elf" "$xout/g7250-boot.elf" "$xa"
  (cd "$xout" && python3 "$here/board/check-size.py" boot g7250-boot.elf app "$xna.elf" app "$xnb.elf" > size.txt) || { cat "$xout/size.txt"; exit 1; }
  cat "$xout/size.txt"
  {
    echo "G7250 EMULATOR KEYING AND DDC0 images (0142 Annex P): never a release, never on a radio. The"
    echo "emulator keying build's simulated board values and pin facts with the emulator DDC0 build's"
    echo "bus permit and simulated P-RX-2; each guard in its own path (the key path, the bus path), both"
    echo "acting only with the emulator's identity present; record ddc0_keyed_max 48, its value under"
    echo "test; the header marks them test images, which the boot stage, the update path and the"
    echo "first-install tool refuse off the emulator."
    echo "emu_keys_build: true"
    echo "emu_ddc0_build: true"
    echo "ddc0_keyed_max: 48"
    # The keying build's board P-RF-3 (calset.rs values::simulated::P_RF_3).
    echo "build_prf3: mode1"
    # Whether the build holds a board P-PWR-2 (calset.rs values::BUILD_P_PWR_2; tb B6): only the
    # emulator keying builds, the reference model's (values::simulated::P_PWR_2).
    echo "build_pwr2: true"
    echo "revision:  $G7250_REV"
    echo "built in:  ${G7250_REPRO_PATH:-$here}"
    echo "repro:     $(if [ "${G7250_REPRO:-0}" = 1 ]; then echo "yes (build.sh --repro with the image option)"; else echo "no (built where the tree was; another path gives other sums)"; fi)"
    echo "toolchain: $(rustc -V 2>/dev/null) / $(cargo -V 2>/dev/null)"
  } > "$xout/BUILD.txt"
  # Gate (openg7250, 15 Dec): its BUILD.txt shows both markers true.
  for mk in "emu_keys_build: true" "emu_ddc0_build: true" "build_prf3: mode1" "build_pwr2: true"; do
    if ! grep -qx "$mk" "$xout/BUILD.txt"; then
      echo "$xout/BUILD.txt: no line $mk" >&2
      exit 1
    fi
  done
  (cd "$xout" && shasum -a 256 BUILD.txt size.txt g7250-boot.elf "$xm.elf" "$xna.elf" "$xna.bin" "$xnb.elf" "$xnb.bin" > EMU-SHA256SUMS)
fi

echo "== F1 test image (HIS 90 step 4; never a product image; on no radio without ON8ST's go at F1)"
# Built on its own (target/f1): its cortex-m-rt has no set-vtor, and building it with the other
# members would unify that feature in (board/f1/Cargo.toml). Programmed by SWD from 0x08020000,
# sector 1 only; never sealed, merged or packaged.
(cd board && cargo build --release -p g7250-f1 --target-dir target/f1)
mkdir -p "$out/f1"
cp board/target/f1/thumbv7em-none-eabihf/release/g7250-f1 "$out/f1/g7250-f1.elf"
python3 board/check-kept-ram.py "$out/f1/g7250-f1.elf"
python3 board/check-fault-vectors.py "$out/f1/g7250-f1.elf"
python3 board/check-safe-margin.py --reset "$out/f1/g7250-f1.elf" --fault "$out/f1/g7250-f1.elf"

echo "== check build: the measurement build (0105; never a release, nothing of it in out/)"
(cd board && cargo build --release -p g7250-app --features measurement --target-dir target/measurement)
mout="$here/out-measurement"
rm -rf "$mout"
if [ "$G7250_MEASUREMENT_IMAGE" = 1 ]; then
  echo "== measurement images (0105, 0123; never a release): out-measurement/, both slots"
  mkdir -p "$mout"
  # Slot B as for the release: the same build linked for slot B (feature slot-b). The radio day
  # flashes the one for the running slot, IDENTIFY tag 23 (spec checklist 4.5, route (a1)).
  (cd board && cargo build --release -p g7250-app --features measurement,slot-b --target-dir target/measurement-slot-b)
  ma="$mout/g7250-app-a-measurement.elf"
  mb="$mout/g7250-app-b-measurement.elf"
  cp board/target/measurement/thumbv7em-none-eabihf/release/g7250-app "$ma"
  cp board/target/measurement-slot-b/thumbv7em-none-eabihf/release/g7250-app "$mb"
  cp "$out/g7250-boot.elf" "$mout/g7250-boot.elf"
  sh board/check-ramfunc.sh "$ma"
  sh board/check-ramfunc.sh "$mb"
  python3 board/check-faultmask.py "$mout/g7250-boot.elf" "$ma" "$mb"
  python3 board/check-no-sleep-in-handler.py "$ma" "$mb"
  python3 board/check-kept-ram.py "$mout/g7250-boot.elf" "$ma" "$mb"
  python3 board/check-stack.py "$mout/g7250-boot.elf" "$ma" "$mb"
  python3 board/check-dtcm.py 12288 "$ma" "$mb"
  python3 board/check-fault-vectors.py "$mout/g7250-boot.elf" "$ma" "$mb"
  python3 board/check-safe-margin.py --reset "$mout/g7250-boot.elf" --fault "$mout/g7250-boot.elf" "$ma" "$mb"
  # The product check refuses each (their texts are on check-no-test-text.py's FORBID list, such
  # as "measurement flag" and "measurement build:"): a measurement image is never taken for a
  # product image.
  for m in "$ma" "$mb"; do
    if python3 board/check-no-test-text.py "$m" > "$mout/no-test-text.txt" 2>&1; then
      echo "$m: the product image check takes the measurement image: it would not see one in out/" >&2
      exit 1
    fi
    echo "check-no-test-text: $(basename "$m") is refused as a product image, as expected"
  done
  rm -f "$mout/no-test-text.txt"
  $tool seal app-a "$ma" --bin "$mout/g7250-app-a-measurement.bin"
  # The first-install tool refuses the measurement image (fw-m2's F1 on ff7e8ac3): no first-install
  # file is ever made from it.
  if $tool first-install "$mout/first-install-refused.bin" "$out/g7250-boot.bin" "$mout/g7250-app-a-measurement.bin" > "$mout/first-install.txt" 2>&1; then
    rm -f "$mout/first-install-refused.bin" "$mout/first-install.txt"
    echo "$mout: g7250-imgtool first-install takes the measurement image" >&2
    exit 1
  fi
  if ! grep -q "not a release image" "$mout/first-install.txt"; then
    cat "$mout/first-install.txt" >&2
    echo "$mout: first-install refused the measurement image for another reason than its marks" >&2
    exit 1
  fi
  rm -f "$mout/first-install.txt"
  echo "first-install: the measurement image is refused, as expected"
  $tool seal app-b "$mb" --bin "$mout/g7250-app-b-measurement.bin"
  $tool check app-a "$ma"
  $tool check app-b "$mb"
  # No image with the boot stage: route (a1) writes only the running slot's range over SWD, never
  # the boot stage or the store. The boot stage's ELF is here for the checks above only.
  (cd "$mout" && python3 "$here/board/check-size.py" boot g7250-boot.elf app g7250-app-a-measurement.elf app g7250-app-b-measurement.elf > size.txt) || { cat "$mout/size.txt"; exit 1; }
  cat "$mout/size.txt"
  {
    echo "G7250 MEASUREMENT images (0105, 0123): never a release. Flash over SWD the one for the running slot"
    echo "(IDENTIFY tag 23), its range only, never the boot stage or the store; never installed as an"
    echo "update (spec checklist 4.5, route (a1); docs/radio-day-build.md section 4)"
    # The marker the emulator's runner looks for (T-A1-104, T-A1-106): this folder holds the
    # measurement image. Never in out/BUILD.txt (checked below, both ways).
    echo "measurement_build: true"
    # No board P-RF-3 in this build (calset.rs values::BUILD_P_RF_3 is None).
    echo "build_prf3: none"
    # Whether the build holds a board P-PWR-2 (calset.rs values::BUILD_P_PWR_2 is None; tb B6).
    echo "build_pwr2: false"
    echo "revision:  $G7250_REV"
    echo "built in:  ${G7250_REPRO_PATH:-$here}"
    echo "repro:     $(if [ "${G7250_REPRO:-0}" = 1 ]; then echo "yes (build.sh --repro --measurement-image)"; else echo "no (built where the tree was; another path gives other sums)"; fi)"
    echo "toolchain: $(rustc -V 2>/dev/null) / $(cargo -V 2>/dev/null)"
    # The 0.7 file whose values are built in (crates/radio/tests/rf_path_0_7.txt, written by
    # tools/rf_path_fixture.py; tests/rf_path_0_7.rs holds the constants to it).
    fx=crates/radio/tests/rf_path_0_7.txt
    if [ -f "$fx" ]; then
      echo "0.7 file:  $(sed -n 's/^file: //p' "$fx")"
      echo "sha256:    $(sed -n 's/^sha256: //p' "$fx")"
    else
      echo "0.7 file:  none (no RF-path values built in: no relays, every key refused)"
    fi
  } > "$mout/BUILD.txt"
  if ! grep -qx "measurement_build: true" "$mout/BUILD.txt"; then
    echo "$mout/BUILD.txt: no measurement_build marker" >&2
    exit 1
  fi
  # The build's board P-RF-3 line in its own folder (fw-m2's T2 on f5c1b683).
  if ! grep -qx "build_prf3: none" "$mout/BUILD.txt"; then
    echo "$mout/BUILD.txt: not build_prf3: none" >&2
    exit 1
  fi
  if ! grep -qx "build_pwr2: false" "$mout/BUILD.txt"; then
    echo "$mout/BUILD.txt: not build_pwr2: false" >&2
    exit 1
  fi
  (cd "$mout" && shasum -a 256 BUILD.txt size.txt g7250-boot.elf g7250-app-a-measurement.elf g7250-app-a-measurement.bin g7250-app-b-measurement.elf g7250-app-b-measurement.bin > SHA256SUMS)
  # The emulator's runner loads a merged boot-plus-slot-A ELF, as in the emulator folders
  # (openg7250, 23 Dec): merged-measurement.elf, made after SHA256SUMS, which stays as it was, and
  # listed with every file in EMU-SHA256SUMS, in the emulator folders' order.
  $tool merge "$mout/merged-measurement.elf" "$mout/g7250-boot.elf" "$ma"
  (cd "$mout" && shasum -a 256 BUILD.txt size.txt g7250-boot.elf merged-measurement.elf g7250-app-a-measurement.elf g7250-app-a-measurement.bin g7250-app-b-measurement.elf g7250-app-b-measurement.bin > EMU-SHA256SUMS)
fi

echo "== flash and RAM per image against the budget"
(cd "$out" && python3 "$here/board/check-size.py" boot g7250-boot.elf app g7250-app-a.elf app g7250-app-b.elf > size.txt) || { cat "$out/size.txt"; exit 1; }
cat "$out/size.txt"

echo "== no test-build text in a product image"
for f in "$out/g7250.elf" "$out/g7250-first-install.bin" "$out/g7250-boot.bin" "$out/g7250-app-a.bin" "$out/g7250-app-b.bin" "$out"/*.g7pk; do
  if grep -a -q "app: TEST" "$f"; then
    echo "$f: holds test-build text (app: TEST)" >&2
    exit 1
  fi
done
for f in "$out/test/g7250-compact.elf" "$out/test/g7250-fill.elf"; do
  if ! grep -a -q "app: TEST" "$f"; then
    echo "$f: a test image without its test text: the check above would see nothing" >&2
    exit 1
  fi
done

echo "== test packages (T-A1-88, 0067): never shipped"
for slot in a b; do
  for case in bad-hw bad-kind bad-entry; do
    $tool test-package "app-$slot" "$out/g7250-app-$slot.bin" "$out/test/g7250-test-$case-$slot.pkg" "$case"
  done
done

echo "== the built packages through the update path (A1.8; crates/update/tests/built_packages.rs)"
# The .g7pk files that leave this build, staged and verified by the stager the radio runs: each
# accepted with the other slot running, refused with its own, refused with a byte flipped; the
# test packages refused at the verify.
G7250_PKG_DIR="$out" cargo test --quiet -p g7250-update --test built_packages

# The image's own README: its commit, where and with what it was built, and how to rebuild it bit
# for bit (README "Build"). A --repro build names the fixed path every builder uses.
{
  echo "G7250 main firmware image"
  # No board P-RF-3 in a release (calset.rs values::BUILD_P_RF_3 is None; Annex P pending).
  echo "build_prf3: none"
  # Whether the build holds a board P-PWR-2 (calset.rs values::BUILD_P_PWR_2 is None; tb B6).
  echo "build_pwr2: false"
  echo "revision:  $G7250_REV"
  echo "built in:  ${G7250_REPRO_PATH:-$here}"
  echo "repro:     $(if [ "${G7250_REPRO:-0}" = 1 ]; then echo "yes (build.sh --repro: the fixed path above)"; else echo "no (built where the tree was; another path gives other sums)"; fi)"
  echo "toolchain: $(rustc -V 2>/dev/null) / $(cargo -V 2>/dev/null)"
  echo
  echo "To rebuild and compare: check out $G7250_REV, run product/firmware/build.sh --repro on a clean"
  echo "tree, and compare out/SHA256SUMS with this folder's. A --repro build of the same commit"
  echo "gives the same sums on any builder (README \"Build\")."
  echo
  echo "g7250-first-install.bin: the boot stage from 0x08020000, 0xFF to 0x08040000, then slot A"
  echo "(0028 Decision 1, the first install through the vendor path). NOT PROVEN ON THE RADIO: whether"
  echo "the vendor path takes this form is an F1 question. It goes on no radio without ON8ST's go at"
  echo "the first install. For the emulator and the bench."
} > "$out/BUILD.txt"
# A release folder never carries the measurement marker (T-A1-104, T-A1-106; out-measurement/ does).
if grep -q "measurement_build" "$out/BUILD.txt"; then
  echo "$out/BUILD.txt: carries the measurement marker" >&2
  exit 1
fi
# The build's board P-RF-3 line in its own folder (fw-m2's T2 on f5c1b683).
if ! grep -qx "build_prf3: none" "$out/BUILD.txt"; then
  echo "$out/BUILD.txt: not build_prf3: none" >&2
  exit 1
fi
if ! grep -qx "build_pwr2: false" "$out/BUILD.txt"; then
  echo "$out/BUILD.txt: not build_pwr2: false" >&2
  exit 1
fi
# Nor the emulator keying build's (0129 (a); out-emu-keys/ does).
mk=emu_keys_build
if grep -q "$mk" "$out/BUILD.txt"; then
  echo "$out/BUILD.txt: carries the emulator keying marker" >&2
  exit 1
fi
# Nor the emulator threshold-mode keying build's (0150 (a); out-emu-keys-prf3/ does).
if grep -q "emu_keys_prf3_build" "$out/BUILD.txt"; then
  echo "$out/BUILD.txt: carries the emulator threshold-mode keying marker" >&2
  exit 1
fi
# Nor the emulator DDC0 build's (0134 (a); out-emu-ddc0/ does).
if grep -q "emu_ddc0_build" "$out/BUILD.txt"; then
  echo "$out/BUILD.txt: carries the emulator DDC0 marker" >&2
  exit 1
fi
# The product image check once more, on every image of out/ as it now is, right before its sums:
# a step after the first check (line "no test-build text" above, the test and measurement builds)
# that wrote into out/ would be caught here (openg7250, 10 Dec; G2 of the emu-keys path review).
echo "== product image check, again, on out/ before its SHA256SUMS"
python3 board/check-no-test-text.py "$out/g7250.elf" "$out/g7250-boot.elf" "$out/g7250-app-a.elf" "$out/g7250-app-b.elf" \
  "$out/g7250-boot.bin" "$out/g7250-app-a.bin" "$out/g7250-app-b.bin" "$out/g7250-first-install.bin"
# The release files by name, no glob (G1): a stray .bin, .g7pk or test .pkg in out/ is then not
# listed, and the exact-contents check below fails on it. The order and the "./" forms are those
# the globs gave, so SHA256SUMS is byte for byte what it was.
release_files="BUILD.txt size.txt g7250.elf g7250-boot.elf g7250-app-a.elf g7250-app-b.elf"
release_files="$release_files ./g7250-app-a.bin ./g7250-app-b.bin ./g7250-boot.bin ./g7250-first-install.bin"
release_files="$release_files ./$pkg_a ./$pkg_b g7250-store-map.txt"
release_files="$release_files test/g7250-app-a-compact.elf test/g7250-app-a-fill.elf test/g7250-compact.elf test/g7250-fill.elf"
release_files="$release_files test/g7250-app-a-duc-blocking.elf test/g7250-duc-blocking.elf"
for case in bad-entry bad-hw bad-kind; do
  for slot in a b; do
    release_files="$release_files test/g7250-test-$case-$slot.pkg"
  done
done
release_files="$release_files f1/g7250-f1.elf"
(cd "$out" && shasum -a 256 $release_files > SHA256SUMS)
echo "== out/ holds exactly what SHA256SUMS lists"
listed=$(cd "$out" && awk '{print $2}' SHA256SUMS | sed 's#^\./##' | sort)
# Only out/'s own SHA256SUMS is left out: a SHA256SUMS in out/test or out/f1 would be a stray
# file and must fail here (fw-m2's R1 on b190eb39).
present=$(cd "$out" && find . -type f ! -path ./SHA256SUMS | sed 's#^\./##' | sort)
if [ "$listed" != "$present" ]; then
  echo "out/ and SHA256SUMS differ (listed, then present):" >&2
  echo "$listed" >&2
  echo "--" >&2
  echo "$present" >&2
  exit 1
fi
echo "== done"
cat "$out/SHA256SUMS"
if [ "$G7250_MEASUREMENT_IMAGE" = 1 ]; then
  echo "== out-measurement/ (never a release)"
  cat "$mout/SHA256SUMS"
fi
if [ "$G7250_EMU_KEYS_IMAGE" = 1 ]; then
  echo "== out-emu-keys/ (never a release, never on a radio)"
  cat "$eout/EMU-SHA256SUMS"
fi
if [ "$G7250_EMU_DDC0_IMAGE" = 1 ]; then
  echo "== out-emu-ddc0/ (never a release, never on a radio)"
  cat "$dout/EMU-SHA256SUMS"
fi
if [ "$G7250_EMU_KEYS_DDC0_IMAGE" = 1 ]; then
  echo "== out-emu-keys-ddc0/ (never a release, never on a radio)"
  cat "$xout/EMU-SHA256SUMS"
fi
