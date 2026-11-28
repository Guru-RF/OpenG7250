"""window_load.py <load file> <from epoch> <to epoch>: the 1-min load samples ("<epoch> ... load averages: x y z")
in the window; prints "samples N max M over30 K clean|SPOILED" and exits 1 when spoiled (a sample over 30, or none)."""
import re
import sys

f, a, b = sys.argv[1], int(sys.argv[2]), int(sys.argv[3])
w = []
for line in open(f):
    m = re.match(r"(\d+) .*load averages?: ([\d.]+)", line)
    if m and a <= int(m.group(1)) <= b:
        w.append(float(m.group(2)))
over = sum(v > 30 for v in w)
bad = bool(over or not w)
print("samples %d max %.2f over30 %d %s" % (len(w), max(w) if w else 0, over, "SPOILED" if bad else "clean"))
sys.exit(1 if bad else 0)
