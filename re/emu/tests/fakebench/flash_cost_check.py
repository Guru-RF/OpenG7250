"""The flash layer's host cost per programmed word (T-EMU-67, 2026-12-06): flash_cost_check.py <test folder>.
T-EMU-67 programs 64 words of sector 7 in a scattered order after an erase, then 64 in order after a second erase.
The layer finds each word by the next word ("next"), a scan of the last word's sector ("sector") or a scan of the
whole bank ("bank": the first word after an erase or a reset). flash-info.txt must give 2 bank, 63 sector and 63 next
words, 128 in all and none not found. Prints the host microseconds per word for each way (the emulated clock stands
while they are spent); exit 0 when the counts hold. The times are figures, not limits: they depend on the host."""
import json
import os
import sys

d = sys.argv[1]
raw = open(os.path.join(d, "flash-info.txt")).read().strip()
v = json.loads(raw[raw.index("{"):]) if "{" in raw else {}
n = {k: v.get("Find" + k.capitalize()) for k in ("next", "sector", "bank")}
us = {k: v.get("Find" + k.capitalize() + "Us") for k in ("next", "sector", "bank")}
ok = (n == {"next": 63, "sector": 63, "bank": 2} and v.get("WordsProgrammed") == 128 and v.get("WordsNotFound") == 0
      and all(isinstance(x, int) for x in us.values()) and isinstance(v.get("FindMaxUs"), int))
per = ", ".join("%s %s words %s us each" % (k, n[k], "%.0f" % (us[k] / n[k]) if n[k] and us[k] is not None else "-")
                for k in ("next", "sector", "bank"))
print("%s: %s; at most %s us for one word; %s words programmed, %s not found" % (
    "ok" if ok else "FAIL", per, v.get("FindMaxUs"), v.get("WordsProgrammed"), v.get("WordsNotFound")))
sys.exit(0 if ok else 1)
