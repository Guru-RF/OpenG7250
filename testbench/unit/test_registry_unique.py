"""Each catalogue id has one test body: a second @test for the same id silently replaced the first (the registry keeps
the last module imported; gate 319 N1: t_proposed's T-B8-16 shadowed t_radio_bodies' with its in-fault case, and
T-B10-12 twice). Read from the source, no network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import ast
import collections
import pathlib
import unittest

PKG = pathlib.Path(__file__).resolve().parent.parent / "testbench"


def registrations(src: str, name: str) -> list[tuple[str, str]]:
    """(id, where) for every id a @test(...) decorator in the source names."""
    out = []
    for node in ast.walk(ast.parse(src)):
        if not isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef)):
            continue
        for d in node.decorator_list:
            if isinstance(d, ast.Call) and isinstance(d.func, ast.Name) and d.func.id == "test":
                for a in d.args:
                    if isinstance(a, ast.Constant) and isinstance(a.value, str):
                        out.append((a.value, f"{name}:{node.lineno} {node.name}"))
                    else:
                        out.append((f"<non-literal {ast.dump(a)[:40]}>", f"{name}:{node.lineno} {node.name}"))
    return out


def duplicates(regs: list[tuple[str, str]]) -> dict:
    by = collections.defaultdict(list)
    for i, where in regs:
        by[i].append(where)
    return {i: w for i, w in by.items() if len(w) > 1}


class Unique(unittest.TestCase):
    def test_finder(self):
        a = '@test("T-X-01")\ndef f(ctx): pass\n@test("T-X-02", "T-X-01", whole=True)\ndef g(ctx): pass\n'
        self.assertEqual(sorted(duplicates(registrations(a, "a"))), ["T-X-01"])
        self.assertEqual(duplicates(registrations('@test("T-X-03")\ndef h(ctx): pass\n', "b")), {})

    def test_no_literal_id_is_missed(self):
        regs = registrations('@test(*IDS)\ndef f(ctx): pass\n', "a")
        self.assertTrue(regs and regs[0][0].startswith("<non-literal"))

    def test_each_id_registered_once(self):
        regs = []
        for p in sorted(PKG.glob("*.py")):
            regs += registrations(p.read_text(), p.name)
        self.assertGreater(len(regs), 300)
        self.assertEqual([i for i, _ in regs if i.startswith("<non-literal")], [], "ids the scan cannot read")
        self.assertEqual(duplicates(regs), {})


if __name__ == "__main__":
    unittest.main()
