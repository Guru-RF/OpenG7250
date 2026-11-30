#!/bin/bash
# lane/tb_extract.sh <tb commit>: the bench at that commit (its testbench folder, from git) into .private/tb-<commit>.
# The commit must be in this clone (git fetch origin tb/v1.1 first).
# git archive runs from the repo root: run in a subdirectory (lib.sh works in re/emu) it keeps only that
# subdirectory's part of the tree, which for <commit>:testbench is nothing (2026-11-30: an empty extract, 1 entry).
# The extract must hold the package (testbench/testbench/__init__.py) and exactly the files git has for the folder,
# or it is removed and the script exits 3.
. "$(dirname "$0")/lib.sh"
TB=$1
git cat-file -e "$TB^{commit}" 2>/dev/null || { echo "no commit $TB here: git fetch origin tb/v1.1"; exit 2; }
TOP="$(git rev-parse --show-toplevel)"
X=".private/tb-$TB"
rm -rf "$X" && mkdir -p "$X" && git -C "$TOP" archive --prefix=testbench/ "$TB:testbench" | tar -x -C "$X" || exit 3
want=$(git -C "$TOP" ls-tree -r --name-only "$TB:testbench" | wc -l | tr -d ' ')
have=$(find "$X/testbench" -type f 2>/dev/null | wc -l | tr -d ' ')
if [ ! -f "$X/testbench/testbench/__init__.py" ] || [ "$have" != "$want" ] || [ "$want" -eq 0 ]; then
  echo "tb_extract.sh: $X is not the bench (package testbench/testbench: $([ -f "$X/testbench/testbench/__init__.py" ] && echo present || echo MISSING); files $have, git has $want): removed"
  rm -rf "$X"
  exit 3
fi
echo "$X: $have files (as git), $(git log -1 --format='%h %s' "$TB" | cut -c1-100)"
