"""mklist.py <tb commit> <image folder> <out json> [ids...]: the bench's emulator list (python3 -m testbench list
--target emulator --include-also --implemented, run in .private/tb-<tb commit>/testbench) with the image folder's
package params set in every test (package_slot_a, package_slot_b, package_bad_<hw|kind|entry>_<a|b>).
With ids, only those tests are kept."""
import json
import os
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import cfg  # noqa: E402

os.chdir(cfg.E)
tb, img, out, ids = sys.argv[1], sys.argv[2], sys.argv[3], sys.argv[4:]
raw = os.path.abspath(".private/tests-%s.json" % tb)
subprocess.run(["python3", "-m", "testbench", "list", "--target", "emulator", "--include-also", "--implemented", "-o", raw],
               cwd=".private/tb-%s/testbench" % tb, check=True)
F = os.path.join(cfg.IMAGES, img)
P = {}
for f in sorted(os.listdir(F)):
    if f.endswith("-slot-a.g7pk"):
        P["package_slot_a"] = f
    if f.endswith("-slot-b.g7pk"):
        P["package_slot_b"] = f
for k in ("hw", "kind", "entry"):
    for s in "ab":
        P["package_bad_%s_%s" % (k, s)] = "g7250-test-bad-%s-%s.pkg" % (k, s)
for v in P.values():
    assert os.path.isfile(os.path.join(F, v)), v
d = json.load(open(raw))
if ids:
    d["tests"] = [t for t in d["tests"] if t["id"] in ids]
for t in d["tests"]:
    p = t.setdefault("params", {})
    for k, v in P.items():
        p[k] = os.path.join(F, v)
have = {t["id"] for t in d["tests"]}
json.dump(d, open(out, "w"), indent=1)
print("list", len(have), "minor", d.get("minor"), "boot", d.get("boot"), "missing", sorted(set(ids) - have), "params", len(P))
