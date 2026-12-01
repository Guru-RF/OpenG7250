#!/usr/bin/env python3
"""lane/take_images.py, the strict import (2026-12-01), no emulator. Holds when, on a made-up image folder with test/ as build.sh writes it:
- an import copies SHA256SUMS and exactly the listed files, flattens test/ to the top byte for byte, and the new
  folder passes its SHA256SUMS; a file SHA256SUMS does not list is not copied;
- lane/mklist.py's package names (slot packages, g7250-test-bad-*.pkg) are then files at the folder's top;
- a listed file missing in the source, or one whose sum differs, fails the import and leaves nothing behind;
- a second import of the same folder is "already imported"; a different folder under the same name is refused;
- two listed files of one name with different bytes fail;
- SHA256SUMS paths written as ./name import the same way.

  python3 tests/baseline/take_images_check.py
"""
import hashlib
import os
import shutil
import subprocess
import sys
import tempfile

E = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
IMP = os.path.join(E, "lane", "take_images.py")
ok = True


def check(name, c, detail=""):
    global ok
    ok &= bool(c)
    print("%s %s%s" % ("ok  " if c else "FAIL", name, "" if c else " | %s" % (str(detail)[:300],)))


TOP = ["g7250-0.1.1-slot-a.g7pk", "g7250-0.1.1-slot-b.g7pk", "g7250-app-a.bin", "g7250-boot.bin", "g7250.elf"]
TEST = ["test/g7250-compact.elf", "test/g7250-fill.elf"] + ["test/g7250-test-bad-%s-%s.pkg" % (k, s)
                                                            for k in ("hw", "kind", "entry") for s in "ab"]


def make(d, files, extra=(), salt="", dot=False):
    os.makedirs(os.path.join(d, "test"), exist_ok=True)
    lines = []
    for i, rel in enumerate(files):
        data = ("%s %d%s\n" % (rel, i, salt)).encode() * 50
        open(os.path.join(d, rel), "wb").write(data)
        lines.append("%s  %s%s" % (hashlib.sha256(data).hexdigest(), "./" if dot else "", rel))
    for rel in extra:
        open(os.path.join(d, rel), "wb").write(b"not listed\n")
    open(os.path.join(d, "SHA256SUMS"), "w").write("\n".join(lines) + "\n")


def run(*a):
    r = subprocess.run([sys.executable, IMP] + list(a), capture_output=True, text=True)
    return r.returncode, (r.stdout + r.stderr).strip()


w = tempfile.mkdtemp(prefix="import-check-")
try:
    src, into = os.path.join(w, "src"), os.path.join(w, "images")
    os.makedirs(src)
    make(src, TOP + TEST, extra=["README.txt", "test/notes.txt"])
    rc, out = run(src, "fw-x", "--into", into)
    check("an import of a good folder succeeds", rc == 0 and "13 listed files OK, 8 flattened" in out
          and "2 unlisted files not copied" in out, out)
    dst = os.path.join(into, "fw-x")
    check("the unlisted files are not copied", not os.path.exists(os.path.join(dst, "README.txt"))
          and not os.path.exists(os.path.join(dst, "test", "notes.txt")))
    names = ["g7250-0.1.1-slot-a.g7pk", "g7250-0.1.1-slot-b.g7pk"] + ["g7250-test-bad-%s-%s.pkg" % (k, s)
                                                                      for k in ("hw", "kind", "entry") for s in "ab"]
    check("mklist's package names are files at the top", all(os.path.isfile(os.path.join(dst, n)) for n in names))
    check("each flat copy equals its test/ file byte for byte",
          all(open(os.path.join(dst, r), "rb").read() == open(os.path.join(dst, os.path.basename(r)), "rb").read()
              for r in TEST))
    r = subprocess.run(["shasum", "-a", "256", "-c", "SHA256SUMS"], cwd=dst, capture_output=True, text=True)
    check("the imported folder passes its SHA256SUMS", r.returncode == 0 and r.stdout.count(": OK") == 13, r.stdout[-200:])
    rc, out = run(src, "fw-x", "--into", into)
    check("a second import of the same folder: already imported", rc == 0 and "already imported" in out, out)
    open(os.path.join(src, "g7250.elf"), "ab").write(b"x")
    rc, out = run(src, "fw-y", "--into", into)
    check("a listed file whose sum differs fails", rc == 1 and "sum differs g7250.elf" in out
          and not os.path.exists(os.path.join(into, "fw-y")), out)
    src2 = os.path.join(w, "src2")
    os.makedirs(src2)
    make(src2, TOP + TEST)
    os.remove(os.path.join(src2, "test", "g7250-test-bad-hw-a.pkg"))
    rc, out = run(src2, "fw-z", "--into", into)
    check("a listed file missing in the source fails (not skipped)", rc == 1 and "missing test/g7250-test-bad-hw-a.pkg" in out
          and not os.path.exists(os.path.join(into, "fw-z")), out)
    src3 = os.path.join(w, "src3")
    os.makedirs(src3)
    make(src3, TOP + TEST, salt=" other build")
    rc, out = run(src3, "fw-x", "--into", into)
    check("another folder under an existing name is refused", rc == 1 and "exists with another import" in out, out)
    src4 = os.path.join(w, "src4")
    os.makedirs(os.path.join(src4, "other"))
    make(src4, TOP + TEST + ["other/g7250-fill.elf"])
    rc, out = run(src4, "fw-w", "--into", into)
    check("two listed files of one name with different bytes fail", rc == 1 and "different bytes" in out
          and not os.path.exists(os.path.join(into, "fw-w")), out)
    src5 = os.path.join(w, "src5")
    os.makedirs(src5)
    make(src5, TOP + TEST, dot=True)
    rc, out = run(src5, "fw-v", "--into", into)
    check("SHA256SUMS paths written as ./name (as build.sh does) import the same way", rc == 0
          and "13 listed files OK, 8 flattened" in out and os.path.isfile(os.path.join(into, "fw-v", "g7250-fill.elf")), out)
    check("no temporary folder left behind", not [f for f in os.listdir(into) if f.startswith(".")], os.listdir(into))
finally:
    shutil.rmtree(w)
print("take_images_check: %s" % ("ok" if ok else "FAIL"))
sys.exit(0 if ok else 1)
