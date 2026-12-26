#!/bin/sh
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
# Test of build.sh --repro's guard, in a throwaway clone of this tree's HEAD (nothing built: the
# guard runs with G7250_REPRO_DRY=1 and stops after it):
# - a clean tree: taken;
# - an untracked file (another job's log in a shared clone): taken, since --repro builds the commit;
# - a changed tracked file: refused (exit 1).
# usage: sh tools/test_repro_guard.sh   (from product/firmware or anywhere in the repo)
set -eu
here=$(cd "$(dirname "$0")/.." && pwd)
top=$(git -C "$here" rev-parse --show-toplevel)
prefix=$(git -C "$here" rev-parse --show-prefix)
t=$(mktemp -d)
trap 'rm -rf "$t"' EXIT
git clone -q --shared "$top" "$t/c"
git -C "$t/c" checkout -q --detach "$(git -C "$here" rev-parse HEAD)"
fw="$t/c/$prefix"
guard() { (cd "$fw" && G7250_REPRO_DRY=1 sh build.sh --repro > "$t/out.txt" 2>&1); }
fail=0
if guard; then echo "ok: a clean tree is taken"; else echo "FAIL: a clean tree refused"; fail=1; fi
echo "another job's log" > "$fw/b.log"
mkdir -p "$fw/board" && echo x > "$fw/board/t.log"
if guard; then echo "ok: untracked files are taken"; else echo "FAIL: untracked files refused"; cat "$t/out.txt"; fail=1; fi
echo "# changed" >> "$fw/README.md"
if guard; then echo "FAIL: a changed tracked file was taken"; fail=1; else echo "ok: a changed tracked file is refused"; fi
exit $fail
