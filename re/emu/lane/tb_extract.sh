#!/bin/bash
# lane/tb_extract.sh <tb commit>: the bench at that commit (its testbench folder, from git) into .private/tb-<commit>.
# The commit must be in this clone (git fetch origin tb/v1.1 first).
. "$(dirname "$0")/lib.sh"
TB=$1
git cat-file -e "$TB^{commit}" 2>/dev/null || { echo "no commit $TB here: git fetch origin tb/v1.1"; exit 2; }
mkdir -p ".private/tb-$TB" && git archive --prefix=testbench/ "$TB:testbench" | tar -x -C ".private/tb-$TB" \
  && echo ".private/tb-$TB: $(git log -1 --format='%h %s' "$TB" | cut -c1-100)"
