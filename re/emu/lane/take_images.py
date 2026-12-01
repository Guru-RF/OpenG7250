#!/usr/bin/env python3
"""take_images.py: import a firmware image folder for the runner, from its own SHA256SUMS only (strict since 2026-12-01).

  python3 lane/take_images.py SRC NAME [--into DIR]

SRC is the build's image folder (e.g. a builder's .work/images/<rev>), NAME the folder name the runner uses (e.g.
fw-bf268ba), DIR the images folder (default: lane_images, as lane/cfg.py gives it). The import:
- reads SRC/SHA256SUMS and fails if a listed file is missing or its SHA-256 differs (never skips one);
- copies SHA256SUMS and exactly the listed files, at their listed paths; a file in SRC that SHA256SUMS does not list
  is not copied (counted in the summary);
- flattens: a listed file in a subfolder (build.sh writes test/g7250-compact.elf, test/g7250-fill.elf and test/*.pkg
  for every builder since 5223767) is also copied to the top by its name, where lane/mklist.py and the bench open it,
  and checked byte for byte against its listed file; two listed files of one name with different bytes fail;
- checks every listed file in the new folder against SHA256SUMS again, then moves the folder into place;
- fails if DIR/NAME exists with another import; an identical one is left as it is ("already imported").
Exit 0 on success, 1 on any failure (nothing is left in DIR then). No sum is printed.
Before 2026-12-01 this script copied every entry flat by its name and wrote a flat SHA256SUMS: a missing file
stopped it half way, an existing folder was overwritten, and two entries of one name were not caught. Folders imported
then keep their flat SHA256SUMS; their files are the same bytes.
"""
import filecmp
import hashlib
import os
import shutil
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))


def sha256(p):
    h = hashlib.sha256()
    with open(p, "rb") as f:
        for b in iter(lambda: f.read(1 << 20), b""):
            h.update(b)
    return h.hexdigest()


def sums(folder):
    """The (hash, relative path) entries of folder/SHA256SUMS."""
    out = []
    for n, line in enumerate(open(os.path.join(folder, "SHA256SUMS")), 1):
        line = line.rstrip("\n")
        if not line.strip():
            continue
        h, sep, rel = line.partition("  ")
        if not sep:
            h, sep, rel = line.partition(" *")
        rel = rel.lstrip("*")
        rel = os.path.normpath(rel) if rel else rel  # "./g7250.elf" as build.sh writes it -> "g7250.elf"
        if not sep or len(h) != 64 or not rel or os.path.isabs(rel) or ".." in rel.split("/"):
            raise SystemExit("SHA256SUMS line %d not 'hash  path' inside the folder: %r" % (n, line[:120]))
        out.append((h.lower(), rel))
    if not out:
        raise SystemExit("SHA256SUMS lists no file")
    return out


def verify(folder, entries):
    bad = []
    for h, rel in entries:
        p = os.path.join(folder, rel)
        if not os.path.isfile(p):
            bad.append("missing %s" % rel)
        elif sha256(p) != h:
            bad.append("sum differs %s" % rel)
    return bad


def flat_plan(entries):
    """name -> relative path of the listed file in a subfolder to be copied to the top."""
    top = {rel for _, rel in entries if "/" not in rel}
    plan = {}
    for h, rel in entries:
        if "/" in rel:
            name = rel.rsplit("/", 1)[1]
            plan.setdefault(name, []).append((h, rel))
    out = {}
    for name, xs in plan.items():
        if len({h for h, _ in xs}) > 1:
            raise SystemExit("two listed files named %s with different bytes: %s" % (name, ", ".join(r for _, r in xs)))
        if name in top:
            ht = [h for h, r in entries if r == name][0]
            if ht != xs[0][0]:
                raise SystemExit("listed %s and %s differ" % (name, xs[0][1]))
            continue  # already at the top, with the same bytes
        out[name] = xs[0][1]
    return out


def main(a):
    into = None
    if "--into" in a:
        i = a.index("--into")
        into = a[i + 1]
        del a[i:i + 2]
    if len(a) != 2:
        raise SystemExit(__doc__)
    src, name = os.path.abspath(a[0]), a[1]
    if "/" in name or name.startswith("."):
        raise SystemExit("NAME is a plain folder name: %r" % name)
    if into is None:
        import cfg
        into = cfg.IMAGES
    into = os.path.abspath(into)
    if not os.path.isfile(os.path.join(src, "SHA256SUMS")):
        raise SystemExit("no SHA256SUMS in %s" % src)
    entries = sums(src)
    bad = verify(src, entries)
    if bad:
        raise SystemExit("source fails its own SHA256SUMS: %s" % "; ".join(bad[:10]))
    plan = flat_plan(entries)
    listed = {rel for _, rel in entries} | {"SHA256SUMS"}
    unlisted = 0
    for root, _, files in os.walk(src):
        for f in files:
            rel = os.path.relpath(os.path.join(root, f), src)
            if rel not in listed:
                unlisted += 1
    dest = os.path.join(into, name)
    if os.path.exists(dest):
        same = (os.path.isfile(os.path.join(dest, "SHA256SUMS"))
                and filecmp.cmp(os.path.join(src, "SHA256SUMS"), os.path.join(dest, "SHA256SUMS"), shallow=False)
                and not verify(dest, entries)
                and all(os.path.isfile(os.path.join(dest, n)) and filecmp.cmp(os.path.join(dest, n), os.path.join(dest, r), shallow=False)
                        for n, r in plan.items()))
        if not same:
            raise SystemExit("%s exists with another import: not overwritten" % dest)
        print("import %s: already imported (%d listed files, %d flattened, all OK)" % (name, len(entries), len(plan)))
        return 0
    os.makedirs(into, exist_ok=True)
    tmp = os.path.join(into, ".%s.import-%d" % (name, os.getpid()))
    try:
        os.makedirs(tmp)
        shutil.copy2(os.path.join(src, "SHA256SUMS"), os.path.join(tmp, "SHA256SUMS"))
        for _, rel in entries:
            os.makedirs(os.path.dirname(os.path.join(tmp, rel)), exist_ok=True)
            shutil.copy2(os.path.join(src, rel), os.path.join(tmp, rel))
        for n, rel in plan.items():
            shutil.copy2(os.path.join(tmp, rel), os.path.join(tmp, n))
            if not filecmp.cmp(os.path.join(tmp, rel), os.path.join(tmp, n), shallow=False):
                raise SystemExit("flat copy %s differs from %s" % (n, rel))
        bad = verify(tmp, entries)
        if bad:
            raise SystemExit("the copy fails SHA256SUMS: %s" % "; ".join(bad[:10]))
        os.rename(tmp, dest)
    finally:
        if os.path.exists(tmp):
            shutil.rmtree(tmp)
    print("import %s: %d listed files OK, %d flattened to the top (byte for byte), %d unlisted files not copied -> %s"
          % (name, len(entries), len(plan), unlisted, dest))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
