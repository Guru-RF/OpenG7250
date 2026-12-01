#!/usr/bin/env python3
"""store.map (2026-12-01, agreed with tb for 0104), no emulator. Holds when:
- the fixture server offers store.map;
- with an image folder whose SHA256SUMS lists g7250-store-map.txt and the file matches: {} answers
  {file: "g7250-store-map.txt", sha256, text} with the text as written (byte for byte, here with a non-ASCII line);
- no image folder, or no store map in SHA256SUMS: ok false "no store map in the image folder";
- the file changed after SHA256SUMS: ok false naming the mismatch; listed but missing: ok false naming it;
- an argument: ok false;
- testlist_run gives the fixture server the ELF's folder as the image folder.

  python3 tests/baseline/store_map_check.py
"""
import hashlib
import os
import sys
import tempfile

E = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
os.chdir(E)
sys.path.insert(0, os.path.join(E, "harness", "g7250emu"))
import benchnet  # noqa: E402

ok = True


def check(name, c, detail=""):
    global ok
    ok &= bool(c)
    print("%s %s%s" % ("ok  " if c else "FAIL", name, "" if c else " | %s" % (str(detail)[:400],)))


check("store.map offered", "store.map" in benchnet.FixtureServer.OFFERED)
fs = benchnet.FixtureServer(lambda: None, lambda *a, **k: None)
try:
    TEXT = "generation 0: number 0x0000, second place 0x0100\ncommit word 0x01F0\nC-3 record 0x0200 (Δ framing)\n"
    with tempfile.TemporaryDirectory() as d:
        fs.image_dir = None
        r = fs.handle("store.map", {})
        check("no image folder: ok false, no store map", r.get("ok") is False and "no store map in the image folder" in r.get("error", ""), r)
        open(os.path.join(d, "g7250.elf"), "wb").write(b"elf")
        open(os.path.join(d, "SHA256SUMS"), "w").write("%s  ./g7250.elf\n" % hashlib.sha256(b"elf").hexdigest())
        fs.image_dir = d
        r = fs.handle("store.map", {})
        check("no store map in SHA256SUMS: ok false", r.get("ok") is False and "no store map in the image folder" in r.get("error", ""), r)
        raw = TEXT.encode("utf-8")
        open(os.path.join(d, "g7250-store-map.txt"), "wb").write(raw)
        with open(os.path.join(d, "SHA256SUMS"), "a") as f:
            f.write("%s  ./g7250-store-map.txt\n" % hashlib.sha256(raw).hexdigest())
        r = fs.handle("store.map", {})
        v = r.get("value") or {}
        check("listed and matching: {file, sha256, text}, the text as written",
              r.get("ok") and v.get("file") == "g7250-store-map.txt" and v.get("sha256") == hashlib.sha256(raw).hexdigest()
              and v.get("text") == TEXT, r)
        r = fs.handle("store.map", {"part": 1})
        check("an argument: ok false", r.get("ok") is False, r)
        open(os.path.join(d, "g7250-store-map.txt"), "wb").write(raw + b"x")
        r = fs.handle("store.map", {})
        check("changed after SHA256SUMS: ok false naming the mismatch", r.get("ok") is False and "does not match" in r.get("error", ""), r)
        os.remove(os.path.join(d, "g7250-store-map.txt"))
        r = fs.handle("store.map", {})
        check("listed but missing: ok false naming it", r.get("ok") is False and "missing" in r.get("error", ""), r)
finally:
    try:
        fs.srv.close()
    except OSError:
        pass
src = open(os.path.join(E, "harness", "g7250emu", "testlist_run.py")).read()
check("testlist_run sets the image folder from the ELF's path", "self.fixtures.image_dir = os.path.dirname(os.path.abspath(elf))" in src)
print("store_map_check: %s" % ("ok" if ok else "FAIL"))
sys.exit(0 if ok else 1)
