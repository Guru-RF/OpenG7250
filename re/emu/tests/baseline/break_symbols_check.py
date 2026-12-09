#!/usr/bin/env python3
"""G7250_BREAK_SYMBOLS (2026-12-09), no emulator. Holds when:
- symbol_matches finds a name as written, a Rust path in legacy mangling ('_ZN...17h<hash>E') and in v0 mangling
  ('_R...' ending in the path's identifiers), and refuses a partial identifier;
- elf_functions reads our own net_test.elf's FUNC symbols (when built) and break_lines gives one 'cpu AddHook' per
  name at that address, the hook file reading registers and memory only (no write, no Pause);
- break_lines refuses a name not found, and gives nothing when the variable is unset;
- run_info records break_symbols and its line says 'not a counted run'."""
import os
import sys
import tempfile

E = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, os.path.join(E, "harness", "g7250emu"))
sys.path.insert(0, os.path.join(E, "lane"))
import product_run  # noqa: E402

fails = 0


def check(name, ok, detail=""):
    global fails
    print("%s %s%s" % ("ok  " if ok else "FAIL", name, "" if ok else " | %s" % (detail,)))
    fails += 0 if ok else 1


funcs = {"main": 0x08000100, "_RNvCs6dWlJzLIJ2Z_7___rustc17rust_begin_unwind": 0x0804B53C,
         "_RNvNtCslXKxBsH9V9k_11g7250_board4stop4stop": 0x080629E6,
         "_RNvNtCslXKxBsH9V9k_11g7250_board4stop9stop_main": 0x08062A00,
         "_ZN4core9panicking9panic_fmt17h0123456789abcdefE": 0x08050000}
sm = product_run.symbol_matches
check("a name as written", sm("main", funcs) == ["main"], sm("main", funcs))
check("v0, a plain name", sm("rust_begin_unwind", funcs) == ["_RNvCs6dWlJzLIJ2Z_7___rustc17rust_begin_unwind"],
      sm("rust_begin_unwind", funcs))
check("v0, a path", sm("g7250_board::stop::stop", funcs) == ["_RNvNtCslXKxBsH9V9k_11g7250_board4stop4stop"],
      sm("g7250_board::stop::stop", funcs))
check("legacy, a path", sm("core::panicking::panic_fmt", funcs) == ["_ZN4core9panicking9panic_fmt17h0123456789abcdefE"],
      sm("core::panicking::panic_fmt", funcs))
check("no partial identifier", sm("main_x", funcs) == [] and sm("op", funcs) == [], (sm("main_x", funcs), sm("op", funcs)))

os.environ.pop("G7250_BREAK_SYMBOLS", None)
os.environ.pop("G7250_BREAK_ELF", None)
check("unset: no lines", product_run.break_lines("unused.elf", tempfile.mkdtemp()) == [])

elf = os.path.join(E, ".private", "bench", "net_test.elf")
if os.path.exists(elf):
    f = product_run.elf_functions(elf)
    check("net_test.elf: FUNC symbols read, main among them", "main" in f and f["main"] & 1 == 0, sorted(f)[:5])
    with tempfile.TemporaryDirectory() as d:
        os.environ["G7250_BREAK_SYMBOLS"] = "main"
        lines = product_run.break_lines(elf, d)
        check("one AddHook at main's address", lines == ["cpu AddHook 0x%08X \"NAME='main'; exec(open('%s').read())\""
                                                         % (f["main"], os.path.join(d, "break-hook.py"))], lines)
        hook = open(os.path.join(d, "break-hook.py")).read()
        check("the hook reads only", "ReadDoubleWord" in hook and "Write" not in hook.replace("_f.write", "").replace(
            ").write", "") and "Pause" not in hook, hook)
        check("the hook logs a clock line (virtual time, CYCCNT, core clock, timers)",
              "cyccnt=" in hook and "0xE0001004" in hook.replace("3758100484", "0xE0001004") and "core_khz" in hook, hook)
        os.environ["G7250_BREAK_SYMBOLS"] = "main,0x0802073B"
        lines = product_run.break_lines(elf, d)
        check("a raw address hooks there, Thumb bit dropped", len(lines) == 2 and lines[1].startswith(
            "cpu AddHook 0x0802073A \"NAME='0x0802073B'"), lines)
        os.environ["G7250_BREAK_SYMBOLS"] = "no_such_function_here"
        try:
            product_run.break_lines(elf, d)
            check("a name not found is refused", False)
        except ValueError as e:
            check("a name not found is refused", "found 0 times" in str(e), e)
        os.environ.pop("G7250_BREAK_SYMBOLS")
else:
    print("skip net_test.elf parts (not built)")

os.environ["G7250_BREAK_SYMBOLS"] = "rust_begin_unwind, g7250_board::stop::stop"
src = open(os.path.join(E, "lane", "run_info.py")).read()
check("run_info records break_symbols", '"break_symbols"' in src and "diagnostics, not a counted run" in src)
os.environ.pop("G7250_BREAK_SYMBOLS")

print("break_symbols_check: %s" % ("PASS" if not fails else "FAIL (%d)" % fails))
sys.exit(1 if fails else 0)
