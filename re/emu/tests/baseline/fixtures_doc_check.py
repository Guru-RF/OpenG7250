#!/usr/bin/env python3
"""docs/FIXTURES.md covers the fixture server (2026-12-01), no emulator. Holds when the reference has:
- exactly one heading "## `<name>`" for every fixture in benchnet.FixtureServer.OFFERED (log.corrupt included:
  G7250_LOG_RING is set for the import), none for a fixture not offered, in OFFERED's order;
- each option of benchnet.FIXTURE_OPTIONS named in its fixture's section;
- an Arguments, Answer, Refusals and Limits part in every section;
- no pin names, register names or 8-digit hex addresses (bench-interface text only);
- the closing section "## Not modelled in every run".

  python3 tests/baseline/fixtures_doc_check.py
"""
import os
import re
import sys

E = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
os.chdir(E)
sys.path.insert(0, os.path.join(E, "harness", "g7250emu"))
os.environ.setdefault("G7250_LOG_RING", "0")     # OFFERED lists log.corrupt only with it
import benchnet  # noqa: E402

ok = True


def check(name, c, detail=""):
    global ok
    ok &= bool(c)
    print("%s %s%s" % ("ok  " if c else "FAIL", name, "" if c else " | %s" % (str(detail)[:400],)))


doc = open("docs/FIXTURES.md").read()
offered = list(benchnet.FixtureServer.OFFERED)
heads = re.findall(r"^## `([^`]+)`\s*$", doc, re.M)
missing = [f for f in offered if heads.count(f) != 1]
check("every offered fixture has exactly one heading", not missing, missing)
extra = [h for h in heads if h not in offered]
check("no heading names a fixture not offered", not extra, extra)
check("the headings are in OFFERED's order", [h for h in heads if h in offered] == offered,
      [(a, b) for a, b in zip(heads, offered) if a != b][:3])

# each section: from its heading to the next level-2 heading
parts = re.split(r"^(## .*)$", doc, flags=re.M)
sections = {}
for i in range(1, len(parts) - 1, 2):
    m = re.match(r"## `([^`]+)`\s*$", parts[i])
    if m:
        sections[m.group(1)] = parts[i + 1]
bad = [(op, o) for op, opts in benchnet.FIXTURE_OPTIONS.items() for o in opts
       if not re.search(r"\b%s\b" % re.escape(o), sections.get(op, ""))]
check("every fixture option is named in its section", not bad, bad)
need = ("Arguments", "Answer", "Refusals", "Limits")
lack = [(f, p) for f in offered for p in need if not re.search(r"^- %s:" % p, sections.get(f, ""), re.M)]
check("every section has Arguments, Answer, Refusals and Limits", not lack, lack)

FORBIDDEN = [r"\bP[A-K]\d{1,2}\b", r"\b0x[0-9A-Fa-f]{8}\b"] + [r"\b%s\b" % w for w in (
    "CFSR", "BFAR", "HFSR", "SHCSR", "SIPR", "SUBR", "RCC_RSR", "Sn_DMAC", "IDR", "MODER")]
hits = [(p, m.group(0)) for p in FORBIDDEN for m in re.finditer(p, doc)]
check("no pin, register or address tokens", not hits, hits)
check("the closing section exists", re.search(r"^## Not modelled in every run\s*$", doc, re.M))
print("fixtures_doc_check: %s" % ("ok" if ok else "FAIL"))
sys.exit(0 if ok else 1)
