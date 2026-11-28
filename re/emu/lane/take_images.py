"""take_images.py <fw image folder> <name>: copy fw's image folder (its SHA256SUMS names every file, test/ ones
included) flat into <product-image folder>/<name>, check each sum at the source and on the copy, and write a flat
SHA256SUMS beside the copies. Prints one line per file and the count; exits 1 on any mismatch. No sum is printed."""
import hashlib
import os
import shutil
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import cfg  # noqa: E402

S, name = os.path.abspath(sys.argv[1]), sys.argv[2]
D = os.path.join(cfg.IMAGES, name)
os.makedirs(D, exist_ok=True)


def sha(p):
    return hashlib.sha256(open(p, "rb").read()).hexdigest()


ents = [line.split() for line in open(os.path.join(S, "SHA256SUMS")) if line.strip()]
bad, out = 0, []
for h, p in ents:
    p = p[2:] if p.startswith("./") else p
    src, dst = os.path.join(S, p), os.path.join(D, os.path.basename(p))
    a = sha(src)
    shutil.copy2(src, dst)
    ok = a == h == sha(dst)
    bad += not ok
    out.append("%s  %s" % (h, os.path.basename(p)))
    print("ok " if ok else "BAD", os.path.basename(p))
open(os.path.join(D, "SHA256SUMS"), "w").write("\n".join(out) + "\n")
print(len(ents), "entries,", bad, "bad ->", D)
sys.exit(1 if bad else 0)
