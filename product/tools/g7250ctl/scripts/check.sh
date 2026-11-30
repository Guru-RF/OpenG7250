#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 ON8ST
#
# Everything a review checks, in one go, from the g7250ctl folder: the tests and clippy with
# warnings as errors, each without and with the live-tests feature, and cargo doc with warnings
# as errors (public and private items). The first failure ends the script with its exit code.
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
echo "== all checks passed"
