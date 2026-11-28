"""cfg.py <key> [default]: print the value of one key of re/emu/local.config (git-ignored), or the default.
Only the key asked for is printed. Lines are "key = value"; "#" starts a comment line.
As a module: E (the re/emu tree), get(key, default), and LOGS and IMAGES as lib.sh sets them."""
import os
import sys

E = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def get(key, default=""):
    p = os.path.join(E, "local.config")
    if os.path.isfile(p):
        for line in open(p):
            if line.lstrip().startswith("#") or "=" not in line:
                continue
            k, v = line.split("=", 1)
            if k.strip() == key and v.strip():
                return v.strip()
    return default


def path(p):
    return p if os.path.isabs(p) else os.path.join(E, p)


LOGS = path(os.environ.get("G7250_LANE_LOGS") or get("lane_logs", ".private/reg-timer"))
IMAGES = path(os.environ.get("G7250_LANE_IMAGES") or get("lane_images", ".private/product-images"))

if __name__ == "__main__":
    print(get(sys.argv[1], sys.argv[2] if len(sys.argv) > 2 else ""))
