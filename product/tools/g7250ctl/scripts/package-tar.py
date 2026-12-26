#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
"""Helper of scripts/package.sh: copy the licence files of every crate linked into the host build,
then write a reproducible tar.gz of a staged folder.

  package-tar.py licences TOOL_DIR DEST   copy each linked crate's LICENSE*/COPYING*/NOTICE*
                                          files to DEST/<crate>-<version>/
  package-tar.py tar STAGE OUT MTIME      write OUT (tar.gz) from STAGE: sorted names, owner 0:0,
                                          modes 0755 (executables) or 0644, every mtime MTIME,
                                          gzip header without a name and with mtime MTIME
"""
import gzip, io, json, os, shutil, subprocess, sys, tarfile


def licences(tool, dest):
    tree = subprocess.run(["cargo", "tree", "--offline", "-e", "normal", "--prefix", "none", "--format", "{p}"], cwd=tool, capture_output=True, text=True, check=True).stdout
    linked = set()
    for line in tree.splitlines():
        parts = line.split()
        if len(parts) >= 2 and parts[1].startswith("v"):
            linked.add((parts[0], parts[1][1:]))
    meta = json.loads(subprocess.run(["cargo", "metadata", "--offline", "--format-version", "1"], cwd=tool, capture_output=True, text=True, check=True).stdout)
    missing = []
    for p in meta["packages"]:
        if (p["name"], p["version"]) not in linked or p["name"].startswith("g7250"):
            continue
        src = os.path.dirname(p["manifest_path"])
        files = sorted(f for f in os.listdir(src) if f.upper().startswith(("LICEN", "COPYING", "NOTICE")))
        if not files:
            missing.append(f'{p["name"]} {p["version"]}')
            continue
        out = os.path.join(dest, f'{p["name"]}-{p["version"]}')
        os.makedirs(out, exist_ok=True)
        for f in files:
            shutil.copyfile(os.path.join(src, f), os.path.join(out, f))
    if missing:
        sys.exit("no licence file in the crate source of: " + ", ".join(missing))


def tar(stage, out, mtime):
    mtime = int(mtime)
    base = os.path.basename(stage.rstrip("/"))
    buf = io.BytesIO()
    with tarfile.open(fileobj=buf, mode="w", format=tarfile.USTAR_FORMAT) as t:
        entries = []
        for root, dirs, files in os.walk(stage):
            dirs.sort()
            for name in sorted(dirs) + sorted(files):
                entries.append(os.path.join(root, name))
        for path in [stage] + sorted(entries):
            rel = os.path.join(base, os.path.relpath(path, stage)) if path != stage else base
            info = t.gettarinfo(path, arcname=os.path.normpath(rel))
            info.uid = info.gid = 0
            info.uname = info.gname = ""
            info.mtime = mtime
            info.mode = 0o755 if (info.isdir() or os.access(path, os.X_OK)) else 0o644
            if info.isreg():
                with open(path, "rb") as f:
                    t.addfile(info, f)
            else:
                t.addfile(info)
    with open(out, "wb") as f:
        with gzip.GzipFile(filename="", mode="wb", fileobj=f, mtime=mtime, compresslevel=9) as g:
            g.write(buf.getvalue())


if __name__ == "__main__":
    if len(sys.argv) == 4 and sys.argv[1] == "licences":
        licences(sys.argv[2], sys.argv[3])
    elif len(sys.argv) == 5 and sys.argv[1] == "tar":
        tar(sys.argv[2], sys.argv[3], sys.argv[4])
    else:
        sys.exit(__doc__)
