#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 ON8ST
#
# A release package of g7250ctl for this host, in target/package/. Nothing is published.
#   g7250ctl-<version>-<commit>-<host triple>.tar.gz holding the binary, README.md, OPERATOR.md,
#   RUNBOOK.md, CALIBRATION.md, DEPENDENCIES.md, LICENSES/GPL-3.0-or-later.txt and, under
#   licences/, the licence files of every crate linked into the binary;
#   SHA256SUMS for the binary and the tarball.
# The version and commit come from `g7250ctl --version`. A tree with uncommitted changes in the
# tool's folder ("-dirty") is refused unless ALLOW_DIRTY=1. The GPL-3.0 text must be at
# LICENSES/GPL-3.0-or-later.txt (GPL_TEXT=FILE points elsewhere, for a trial). The tarball is reproducible: sorted names, owner 0:0, and the
# commit's time as every mtime (scripts/package-tar.py).
# Extra cargo flags (for example --offline) can be given in CARGO_FLAGS.
# The build is reproducible for one checkout path: the tree's root, CARGO_HOME and the build's
# target folder are remapped (--remap-path-prefix), so no local path is left in the binary, and
# two builds of one commit at the same path are the same bytes. Built at another path the binary
# differs: cargo hashes a path dependency's absolute path into its symbol names (-C metadata), and
# the linker's LC_UUID follows the target folder's path. Build at one fixed path to compare.
set -eu
cd "$(dirname "$0")/.."
flags=${CARGO_FLAGS:-}
gpl=${GPL_TEXT:-LICENSES/GPL-3.0-or-later.txt}
if [ ! -s "$gpl" ]; then
    echo "package: $gpl is missing: g7250ctl is GPL-3.0-or-later and its text goes into the package" >&2
    exit 1
fi
root=$(cd ../../.. && pwd)
target="$(pwd)/target/package-build"
cargo_home=${CARGO_HOME:-$HOME/.cargo}
remap="--remap-path-prefix=$root=/g7250 --remap-path-prefix=$cargo_home=/cargo --remap-path-prefix=$target=/target"
RUSTFLAGS="${RUSTFLAGS:+$RUSTFLAGS }$remap" CARGO_TARGET_DIR="$target" cargo build $flags --release
bin="$target/release/g7250ctl"
version=$("$bin" --version)
case "$version" in
    *-dirty*)
        if [ "${ALLOW_DIRTY:-0}" != 1 ]; then
            echo "package: '$version': uncommitted changes in the tool's folder; commit first (or ALLOW_DIRTY=1 for a trial)" >&2
            exit 1
        fi
        ;;
esac
# "g7250ctl 0.1.0 (commit 3c4b4f9...)" -> 0.1.0 and the commit.
ver=$(echo "$version" | awk '{print $2}')
commit=$(echo "$version" | awk '{print $4}' | tr -d ')')
host=$(rustc -vV | awk '/^host:/ {print $2}')
name="g7250ctl-$ver-$commit-$host"
out=target/package
stage="$out/$name"
rm -rf "${stage:?}"
mkdir -p "$stage/LICENSES" "$stage/licences"
cp "$bin" "$stage/"
cp README.md OPERATOR.md RUNBOOK.md CALIBRATION.md DEPENDENCIES.md "$stage/"
cp "$gpl" "$stage/LICENSES/GPL-3.0-or-later.txt"
python3 -I scripts/package-tar.py licences . "$stage/licences"
# The commit's time, so that two packages of one commit are the same bytes.
mtime=$(git log -1 --format=%ct 2>/dev/null || echo 0)
python3 -I scripts/package-tar.py tar "$stage" "$out/$name.tar.gz" "$mtime"
(cd "$out" && shasum -a 256 "$name/g7250ctl" "$name.tar.gz" > "$name.SHA256SUMS")
echo "package: $out/$name.tar.gz"
cat "$out/$name.SHA256SUMS"
