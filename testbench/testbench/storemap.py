"""The build's store map (0104, accepted 5 Dec 2026): fw writes it next to its packages, the emulator's
fixture store.map serves it as text ({file, sha256, text}), and the bench parses it here. Format: fw-m2's note of
2026-12-01 (prep/0104 c1634c5): `key = value`, two spaces then a remark; `#` comments; `[section]` headers;
numbers decimal or 0x hex; addresses absolute; store fields little-endian. Unknown keys are ignored; a missing key
that the bench needs refuses the file.

MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST.
"""
from __future__ import annotations

import hashlib
import struct
import zlib

NEEDED = {"sectors": ("sector0", "sector1", "flash_word"),
          "record": ("magic", "kind", "length", "crc", "payload"),
          "kinds": ("6", "9", "10"),
          "generation": ("begin", "number_second_place", "commit_address", "c3_record", "commit_word")}
BEGIN, COMMIT, C3 = 9, 6, 10
FIRST_VERSION = 2  # the map's [kinds] 9: "version 2 = a first generation" (no commit word; A1.10)


class MapError(ValueError):
    pass


def parse(text: str) -> dict[str, dict[str, str]]:
    """{section: {key: value}}; the value is the text after "= " up to the first two spaces."""
    out: dict[str, dict[str, str]] = {}
    sec = None
    for raw in text.splitlines():
        line = raw.rstrip()
        if not line or line.lstrip().startswith("#"):
            continue
        if line.startswith("[") and line.endswith("]"):
            sec = line[1:-1].strip()
            out.setdefault(sec, {})
            continue
        if sec is None or " = " not in line:
            raise MapError(f"not a key = value line: {raw!r}")
        k, v = line.split(" = ", 1)
        out[sec][k.strip()] = v.split("  ", 1)[0].strip()
        out[sec]["~" + k.strip()] = v.strip()  # the whole right side, remark included
    for sec, keys in NEEDED.items():
        for k in keys:
            if k not in out.get(sec, {}):
                raise MapError(f"the map lacks [{sec}] {k}")
    return out


def num(v: str) -> int:
    return int(v.split()[0], 0)


class StoreMap:
    def __init__(self, text: str):
        self.m = parse(text)
        s = self.m["sectors"]
        self.sectors = [tuple(int(x, 0) for x in s[f"sector{i}"].split("-")) for i in (0, 1)]
        self.flash_word = num(s["flash_word"])
        r = self.m["record"]
        # "magic = 0  u32 0x54533747 ("G7ST")": offset 0, the value in the remark
        hexes = [w for w in r["~magic"].split() if w.lower().startswith("0x")]
        if num(r["magic"]) != 0 or not hexes:
            raise MapError(f"[record] magic: {r['~magic']!r}")
        self.magic = int(hexes[0], 16)
        self.header = num(r["payload"])
        g = self.m["generation"]
        # "sector start + 16", "commit_address - 64", "commit_address + 16": the offsets fw names
        self.second_off = int(g["number_second_place"].split("+")[1])
        self.commit_ptr_off = int(g["commit_address"].split("+")[1])
        self.c3_back = int(g["c3_record"].split("-")[1])
        self.commit_word_off = int(g["commit_word"].split("+")[1])
        # [room] kept_at_end (fw, 7 Dec 2026): bytes at a sector's end kept for the factory-reset mark and the C-3 state
        # records; a record that does not fit before them makes the store compact. Absent in maps before it: 0.
        self.kept_at_end = num(self.m["room"]["kept_at_end"]) if "kept_at_end" in self.m.get("room", {}) else 0

    def sector_of(self, address: int) -> int | None:
        for i, (lo, hi) in enumerate(self.sectors):
            if lo <= address < hi:
                return i
        return None

    def word_of(self, address: int) -> int:
        """The flash word (its address) that holds `address`: an ECC fault or a cut hits a whole word."""
        return address - address % self.flash_word

    def begin(self, sector_start: int, head: bytes) -> dict | None:
        """The begin record at a sector's start, from its first bytes (at least header + 8): {generation,
        commit_address, commit_word, c3_record, words, first}; None when magic, kind or CRC do not check (no generation)."""
        if len(head) < self.header + 8:
            return None
        magic, kind, _ver, length, _seq, crc = struct.unpack_from("<IBBHII", head, 0)
        if magic != self.magic or kind != BEGIN or length < 8:
            return None
        if zlib.crc32(head[:12] + head[self.header:self.header + length]) & 0xFFFFFFFF != crc:
            return None
        gen = struct.unpack_from("<I", head, self.second_off)[0]
        commit = struct.unpack_from("<I", head, self.commit_ptr_off)[0]
        return {"generation": gen, "first": _ver == FIRST_VERSION,
                "commit_address": commit, "commit_word": commit + self.commit_word_off,
                "c3_record": commit - self.c3_back,
                "words": {"second_place": self.word_of(sector_start + self.second_off),
                          "commit_word": self.word_of(commit + self.commit_word_off),
                          "c3_record": [self.word_of(commit - self.c3_back),
                                        self.word_of(commit - self.c3_back + self.flash_word)]}}


def why_not_begin(smap: "StoreMap", head: bytes) -> str:
    """Why a sector start holds no begin record, in header fields only (never the bytes: a sector may start with a
    secret record): magic matched, kind, version, length, CRC checked."""
    if len(head) < 16:
        return f"{len(head)} bytes read"
    if head[:16] == b"\xff" * 16:
        return "erased"
    magic, kind, ver, length, _seq, crc = struct.unpack_from("<IBBHII", head, 0)
    crc_ok = None
    if magic == smap.magic and length <= len(head) - smap.header:
        crc_ok = zlib.crc32(head[:12] + head[smap.header:smap.header + length]) & 0xFFFFFFFF == crc
    return (f"magic {'ok' if magic == smap.magic else 'other'}, kind {kind}, version {ver}, length {length}, "
            f"crc {'ok' if crc_ok else 'bad' if crc_ok is False else 'not checked'}")


def from_fixture(ctx) -> StoreMap | None:
    """The map the fixture store.map serves, its sha256 checked; None (with a part) where it is not offered."""
    if "store.map" not in ctx.endpoint.get("fixtures", []):
        return None
    try:
        r = ctx.fixture("store.map") or {}
    except Exception as e:  # ok false: "no store map in the image folder" until fw ships one
        ctx.part(f"the places from the build's store map (0104): store.map answered {e}")
        return None
    text = r.get("text") or ""
    ctx.check("store.map: the text matches its sha256", hashlib.sha256(text.encode()).hexdigest() == r.get("sha256"),
              f"file {r.get('file')}")
    try:
        return StoreMap(text)
    except MapError as e:
        ctx.check("store.map: the map has every key the bench needs", False, str(e))
        return None
