#!/bin/sh
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
#
# Everything a review checks, in one go, from the g7250ctl folder: the tests and clippy with
# warnings as errors, each without and with the live-tests feature, and cargo doc with warnings
# as errors (public and private items), the test of scripts/p2-capture-check.py, and clippy (a
# cargo check with lints) for each release target that is installed: it compiles for the target
# but neither links nor runs there. A target that is not installed is named and skipped. The
# first failure ends the script with its exit code.
# Extra cargo flags (for example --offline) can be given in CARGO_FLAGS.
set -eu
cd "$(dirname "$0")/.."
flags=${CARGO_FLAGS:-}
for features in "" "--features live-tests"; do
    echo "== tests ${features:-(default)}"
    cargo test $flags $features
    echo "== clippy ${features:-(default)}"
    cargo clippy $flags --all-targets $features -- -D warnings
    echo "== doc ${features:-(default)}"
    RUSTDOCFLAGS='-D warnings' cargo doc $flags --no-deps $features
    RUSTDOCFLAGS='-D warnings' cargo doc $flags --no-deps --document-private-items $features
done
echo "== the release targets (cargo clippy --target, no link)"
sysroot=$(rustc --print sysroot)
for t in x86_64-apple-darwin aarch64-apple-darwin x86_64-unknown-linux-gnu aarch64-unknown-linux-gnu x86_64-pc-windows-msvc; do
    if [ -d "$sysroot/lib/rustlib/$t" ]; then
        echo "-- $t"
        cargo clippy $flags --target "$t" --all-targets -- -D warnings
    else
        echo "-- $t: not installed, skipped"
    fi
done
echo "== p2-capture-check.py on the faulty capture"
python3 -I scripts/test_p2_capture_check.py
echo "== all checks passed"
