"""Firmware update of this firmware (A1.8; Annex M Tables M-1, M-2, M-4), phase 1: the own-image
path. T-A1-05, -23, -33, -59 (own image), -67 (slot-linked images and the trial boot), -78, -79,
T-B8-10. The foreign image and the streaming installer (A1.8a) come later.

Every test reads the running slot, the version and the flash layout from IDENTIFY (tags 4, 23,
25), so that it works whatever an earlier test installed, and ends with a RESTART so that no
update state is left behind.

MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST.
"""
from __future__ import annotations

import hashlib
import struct
import time
from contextlib import contextmanager

from .p2 import Elapsed  # host and radio time windows (the host-clock audit, 2 Dec)
from .core import is_model, Blocked, Ctx, PartSkip, RadioClock, Skip, judge_silent, radio_wait, test
from .mgmt import Mgmt
from .p2 import (PORT_REG, STREAM_STATUS, TX_MODE_CLASS, Host, parse_regs, value, wait_reachable, write_status)
from .update import HW_ID, SECTOR, Updater, header, image, layout, version_of

SMALL = 2048 + 100  # five blocks, the last one short
# Kept a multiple of neither 512 (a short last block) nor 32 (a partial last flash word). A
# synthetic SMALL image has no image record of this firmware: it gets 55 at UPDATE_VERIFY (0067)
# and tag 9 = 0; only good_package() verifies.
assert SMALL % 512 and SMALL % 32, "SMALL must leave a short last block and a partial last flash word"


def secret(ctx) -> bytes:
    from .t_mgmt import secret_of
    return secret_of(ctx)


def restart(ctx, u: Updater):
    """End the test with a commanded reset (the update state lasts until a restart, A1.8)."""
    r = u.req("RESTART")
    ctx.check("RESTART at the end of the test: 0", r is not None and r["status"] == 0, f"status {r['status'] if r else None}")
    time.sleep(0.2)
    wait_reachable(ctx, "RESTART")


@contextmanager
def updating(ctx, s: bytes, restart_at_end: bool = True):
    """A management socket holding the write session; at the end, also after an error, a
    RESTART so that no update state is left for the next test."""
    with Mgmt(ctx.net) as c:
        c.clock = RadioClock(ctx)
        u = Updater(c, s)
        try:
            yield u
        finally:
            if restart_at_end:
                restart(ctx, u)
            else:
                u.req("END_WRITE_SESSION")  # leave the write session free for the next test
            if getattr(c, "stale", 0):
                ctx.notes.append(f"{c.stale} late management replies (to an earlier request id) set aside")


def facts(ctx, u: Updater):
    """(running slot, other slot, version, layout) from IDENTIFY, or Skip."""
    t = u.identify()
    if not t:
        from .core import Missing
        raise Missing(f"IDENTIFY: {u.c.why or 'no reply to the request and 5 retransmissions 500 ms apart (A1.4)'}"
                      if getattr(u, "no_identify", False) else "IDENTIFY: a status other than 0")
    lay = layout(t)
    run = t.get(23, b"")[:1]
    if not lay or run not in (b"\x01", b"\x02"):
        raise Skip(f"IDENTIFY has no flash layout (tag 25: {t.get(25)!r}) or running slot (tag 23: {t.get(23)!r})")
    slot = run[0]
    return slot, 3 - slot, version_of(t) or (0, 0, 0), lay


def newer(v):
    return (v[0], v[1], (v[2] + 1) & 0xFFFF)


def slot_bytes(lay, slot: int) -> int:
    return lay[slot - 1][1] * SECTOR


def pkg(img: bytes, version, slot: int, **kw) -> bytes:
    return header(len(img), hashlib.sha256(img).digest(), version=version, slot=slot, **kw)


def real_package(ctx, slot: int, name: str = "package_slot"):
    """(header, image, fields) of the runner's package for that slot (params.package_slot_a,
    package_slot_b: package files of Annex M built on the firmware side, read as opaque bytes), or
    None."""
    from pathlib import Path
    from .update import parse_package
    path = ctx.params.get(f"{name}_{'ab'[slot - 1]}")
    return parse_package(Path(path).read_bytes()) if path else None


def good_package(ctx, slot: int, ver, seed: int):
    """(image, header, version) of a package that passes UPDATE_VERIFY and whose trial can run
    (0067): the runner's real package for that slot; on the reference model a synthetic image
    with the model's image record; else PartSkip (a synthetic image fails the image check)."""
    from .update import model_image
    real = real_package(ctx, slot)
    if real:
        h, img, f = real
        if f["slot"] not in (0, slot):
            raise PartSkip(f"params.package_slot_{'ab'[slot - 1]} is linked for slot {f['slot']}")
        return img, h, f["version"]
    if is_model(ctx.endpoint):
        img = model_image(SMALL, slot, newer(ver), seed=seed)
        return img, pkg(img, newer(ver), slot), newer(ver)
    raise PartSkip(f"needs a real package (params.package_slot_{'ab'[slot - 1]}) to pass UPDATE_VERIFY")


trial_package = good_package


@test("T-A1-79")
def t_a1_79(ctx: Ctx):
    s = secret(ctx)
    with updating(ctx, s) as u:
        t = u.identify()
        v = t.get(25)
        if not ctx.check("IDENTIFY tag 25 present with length 6 (0062)", v is not None and len(v) == 6, repr(v)):
            return
        lay = layout(t)
        ranges = [set(range(a, a + n)) for a, n in lay]
        ctx.check("slots A, B and the store do not overlap", not (ranges[0] & ranges[1] or ranges[0] & ranges[2] or ranges[1] & ranges[2]),
                  str(lay))
        ctx.check("all lie within sectors 2 to 7 (never 0 or 1)", all(r and min(r) >= 2 and max(r) <= 7 for r in ranges), str(lay))
        run = t.get(23, b"")[:1]
        ctx.check("tag 23 names a slot (1 or 2) and the running image version is set",
                  run in (b"\x01", b"\x02") and (version_of(t) or (0, 0, 0)) != (0, 0, 0), f"tag 23 {run!r}, tag 4 {t.get(4)!r}")
        restart(ctx, u)
        u = Updater(u.c, s)
        t2 = u.identify()
        ctx.eq("tag 25 unchanged across a restart", t2.get(25), v)
        ctx.notes.append("tag 25 across an update: judged in T-A1-67")


@test("T-A1-78")
def t_a1_78(ctx: Ctx):
    s = secret(ctx)
    with updating(ctx, s) as u:
        run, other, ver, lay = facts(ctx, u)
        size = slot_bytes(lay, other)
        sha = b"\0" * 32
        r = u.begin(header(size + 1, sha, version=newer(ver), slot=other))
        ctx.eq(f"slot size + 1 ({size + 1} bytes) for slot {other}: 61 (A1.8; 0061, 0062)", r["status"] if r else None, 61)
        st = u.status()
        ctx.eq("and nothing written: UPDATE_STATUS idle", (st or {}).get("state"), 0)
        r = u.begin(header(size + 1, sha, version=newer(ver), slot=other, hw=HW_ID + 1))
        ctx.eq("wrong hardware id, oversized: 51 (51 comes before 61)", r["status"] if r else None, 51)
        r = u.begin(header(size + 1, sha, version=newer(ver), slot=run))
        ctx.eq("for the running slot, oversized: 63 (63 comes before 61)", r["status"] if r else None, 63)
        r = u.begin(header(16, sha, version=newer(ver), slot=run))
        ctx.eq("for the running slot, small: 63", r["status"] if r else None, 63)
        older = (0, 0, 1) if ver > (0, 0, 1) else None
        if older:
            r = u.begin(header(size + 1, sha, version=older, slot=other))
            ctx.eq("too large and older than the running image, no downgrade flag: 61 (61 comes before 52)",
                   r["status"] if r else None, 61)
            r = u.begin(header(16, sha, version=older, slot=other))
            ctx.eq("older, small, no downgrade flag: 52", r["status"] if r else None, 52)
        else:
            ctx.notes.append("older-image part not run: the running version is the lowest")
        r = u.begin(header(size, sha, version=newer(ver), slot=other))
        ctx.eq(f"exactly the slot size ({size} bytes): accepted", r["status"] if r else None, 0)
        if r and r["status"] == 0:
            ctx.eq("block count for the slot size", struct.unpack(">I", r["payload"][2:6])[0], (size + 511) // 512)
            u.req("UPDATE_ABORT")


@test("T-A1-06")
def t_a1_06(ctx: Ctx):
    """An older image is refused without the downgrade flag (52) and accepted, logged, with it (A1.8 U-8; Table M-1
    UPDATE_BEGIN flags bit 1). The older version: 0.0.1 below the running one; where the running version is the
    lowest, nothing older exists: a skip."""
    from .mgmt import read_log
    from .update import FLAG_DOWNGRADE
    s = secret(ctx)
    with updating(ctx, s) as u:
        run, other, ver, lay = facts(ctx, u)
        if ver <= (0, 0, 1):
            raise Skip(f"the running version {ver} is the lowest: no older image to send")
        older = (0, 0, 1)
        img = image(SMALL, seed=6)
        hdr = header(len(img), hashlib.sha256(img).digest(), version=older, slot=other)
        r = u.begin(hdr)
        ctx.eq("an older image without the downgrade flag: 52", r["status"] if r else None, 52)
        ctx.eq("and nothing changes: UPDATE_STATUS idle", (u.status() or {}).get("state"), 0)
        n0 = max([e[0] for e in read_log(u.c)], default=-1)
        r = u.begin(hdr, FLAG_DOWNGRADE)
        ctx.eq("the same with the downgrade flag: accepted (0)", r["status"] if r else None, 0)
        new = [e[2] for e in read_log(u.c, n0 + 1)]
        ctx.check("the downgrade logged (a line naming it; the text is not fixed)",
                  any("downgrade" in x.lower() for x in new), f"{new[-4:]}")
        if r and r["status"] == 0:
            u.req("UPDATE_ABORT")


@test("T-A1-07")
def t_a1_07(ctx: Ctx):
    """A block with a bad CRC-32 is rejected (53) and requested again: the same block sent again with its right CRC
    is taken, and the transfer completes and verifies; an image for other hardware is refused (51) before anything
    is written (A1.8)."""
    s = secret(ctx)
    with updating(ctx, s) as u:
        run, other, ver, lay = facts(ctx, u)
        img = image(SMALL, seed=7)
        r = u.begin(pkg(img, newer(ver), other, hw=0x1234))
        ctx.eq("an image for other hardware: 51", r["status"] if r else None, 51)
        ctx.eq("before anything is written: UPDATE_STATUS idle", (u.status() or {}).get("state"), 0)
        img, hdr, _ = good_package(ctx, other, ver, 7)  # one that passes UPDATE_VERIFY (a synthetic image does not)
        r = u.begin(hdr)
        if not ctx.eq("UPDATE_BEGIN for this hardware: accepted", r["status"] if r else None, 0):
            return
        st, at = u.blocks(img, bad_crc=1)
        ctx.eq("block 1 with a wrong CRC-32: 53", (st, at), (53, 1))
        ctx.eq("not taken: blocks received 1", (u.status() or {}).get("received"), 1)
        st, at = u.blocks(img, start=1)
        ctx.eq("block 1 sent again with its right CRC, and the rest: taken (0)", st, 0)
        r = u.req("UPDATE_VERIFY")
        ctx.eq("then the image verifies: UPDATE_VERIFY 0", r["status"] if r else None, 0)
        u.req("UPDATE_ABORT")


@test("T-A1-31")
def t_a1_31(ctx: Ctx):
    """SWITCH_LEVEL during a firmware update gets status 58 and changes nothing (A1.8; Table A1-3: 58 before 57 and
    50), and the update state is kept."""
    s = secret(ctx)
    with updating(ctx, s) as u:
        run, other, ver, lay = facts(ctx, u)
        img = image(SMALL, seed=31)
        r = u.begin(pkg(img, newer(ver), other))
        if not ctx.eq("UPDATE_BEGIN accepted", r["status"] if r else None, 0):
            return
        r = u.req("SWITCH_LEVEL", b"\x01")
        ctx.eq("SWITCH_LEVEL during the update: 58", r["status"] if r else None, 58)
        ctx.eq("the update state kept (UPDATE_STATUS not idle)", (u.status() or {}).get("state", 0) != 0, True)
        u.req("UPDATE_ABORT")


def sector_of(e: dict) -> int | None:
    """The flash sector of a flash.log entry: from its address (a hex string such as "0x080E0060", as t_flash reads
    it, or a number), else its sector field."""
    a = e.get("address")
    if a is None:
        return e.get("sector")
    return ((int(a, 0) if isinstance(a, str) else int(a)) - 0x0800_0000) // SECTOR


@test("T-A1-56", own_boot=True, whole=True)
def t_a1_56(ctx: Ctx):
    """No update writes the vendor bootloader region (sector 0) or the option bytes; an update to an image of this
    firmware writes neither the boot stage (sector 1) nor the running slot; only the streaming installation writes
    sector 1 (A1.8a item 1). Judged on flash.log (the model's, the emulator's) over a full update of the other slot,
    its activation and the trial boot's confirmation; the installation half is a part (A1.8a item 3, T-A1-54)."""
    from .flash import check_flash
    from .t_flash import flog
    ctx.need("flash.log")
    s = secret(ctx)
    ctx.fixture("flash.log", action="start")
    with updating(ctx, s, restart_at_end=False) as u:
        run, other, ver, lay = facts(ctx, u)
        img, hdr, newver = good_package(ctx, other, ver, 56)
        st, step = u.full(img, hdr)
        if not ctx.eq(f"an update of slot {other}: transferred and verified", (st, step), (0, "verified")):
            u.req("UPDATE_ABORT")
            return
        r = u.req("UPDATE_ACTIVATE", b"\x00")
        ctx.eq("UPDATE_ACTIVATE: 0", r["status"] if r else None, 0)
    time.sleep(0.3)
    wait_reachable(ctx, "UPDATE_ACTIVATE")
    from .core import radio_poll
    with updating(ctx, s, restart_at_end=False) as u:
        radio_poll(ctx, 20, lambda: u.identify().get(10) != b"\x01", clock=u.c.clock)  # the trial confirms itself
    entries = flog(ctx)
    for name, ok_, detail in check_flash(entries):
        ctx.check(f"over the update: {name}", ok_, detail)
    sector = sector_of
    writes = [e for e in entries if e.get("op") in ("erase", "program")]
    first_run, n_run = lay[run - 1]
    first_oth, n_oth = lay[other - 1]
    ctx.eq("the boot stage (sector 1) neither erased nor programmed", [e for e in writes if sector(e) == 1], [])
    ctx.eq(f"the running slot (sectors {first_run}-{first_run + n_run - 1}) neither erased nor programmed",
           [e for e in writes if first_run <= sector(e) < first_run + n_run], [])
    ctx.check(f"the update wrote the other slot (sectors {first_oth}-{first_oth + n_oth - 1})",
              any(first_oth <= sector(e) < first_oth + n_oth for e in writes), f"{len(writes)} writes")
    ctx.part("only the streaming installation writes sector 1: the installation (A1.8a item 3) runs where installer.state "
             "is offered, judged by T-A1-54 and -55")


t_a1_56.flash_log_own = True  # the test reads flash.log itself (core's run-wide rules would start it again)


UPDATE_STEPS = ("after UPDATE_BEGIN", "after half the blocks", "after every block", "after UPDATE_VERIFY",
                "after UPDATE_ACTIVATE's reply", "in the trial boot, before it confirms", "after the trial confirmed")


def bootable_after(ctx, s: bytes, label: str, versions: tuple):
    """After a power cycle: the radio answers, and IDENTIFY shows a running image the image check finds good (tag 9
    byte 0 = 1), of one of the two versions, in a slot."""
    wait_reachable(ctx, label, 40)
    with updating(ctx, s, restart_at_end=False) as u:
        t = u.identify()
    integ, slot, v = (t.get(9) or b"\x00")[:1], t.get(23, b"")[:1], version_of(t)
    ctx.check(f"{label}: a bootable image runs (IDENTIFY answered, tag 9 running image good, a slot, version "
              f"{' or '.join(str(x) for x in versions)})", integ == b"\x01" and slot in (b"\x01", b"\x02") and v in versions,
              f"tag 9 {integ!r}, slot {slot!r}, version {v}")


@test("T-A1-08", own_boot=True)
def t_a1_08(ctx: Ctx):
    """Power loss at each step of an update to an image of this firmware leaves a bootable image (A1.8; reference
    model): a power cycle after UPDATE_BEGIN, after half the blocks, after every block, after UPDATE_VERIFY, after
    UPDATE_ACTIVATE's reply, in the trial boot before it confirms, and after it confirmed; each time the radio comes
    back running an image the image check finds good, the old or the new version. The foreign image (A1.8a item 3) is
    excluded (T-A1-54). On the emulator power.cut cuts inside a flash write (T-A1-86, -92); here the cuts fall between
    the steps."""
    ctx.need("power.cycle")
    from .core import radio_poll
    s = secret(ctx)
    for k, step in enumerate(UPDATE_STEPS):
        with updating(ctx, s, restart_at_end=False) as u:
            run, other, ver, lay = facts(ctx, u)
            img, hdr, newver = good_package(ctx, other, ver, 800 + k)
            r = u.begin(hdr)
            if not ctx.eq(f"{step}: UPDATE_BEGIN accepted", r["status"] if r else None, 0):
                return
            nblocks = (len(img) + 511) // 512
            if k >= 1:
                st, _ = u.blocks(img[:(nblocks // 2) * 512] if k == 1 else img)
                ctx.eq(f"{step}: the blocks taken", st, 0)
            if k >= 3:
                r = u.req("UPDATE_VERIFY")
                ctx.eq(f"{step}: UPDATE_VERIFY 0", r["status"] if r else None, 0)
            if k >= 4:
                r = u.req("UPDATE_ACTIVATE", b"\x00")
                ctx.eq(f"{step}: UPDATE_ACTIVATE 0", r["status"] if r else None, 0)
        if k >= 5:
            time.sleep(0.3)
            wait_reachable(ctx, f"{step}: the trial boot", 40)
            if k == 6:
                with updating(ctx, s, restart_at_end=False) as u:
                    radio_poll(ctx, 20, lambda: u.identify().get(10) != b"\x01", clock=u.c.clock)
        ctx.fixture("power.cycle")
        bootable_after(ctx, s, f"a power loss {step}", (ver, newver))


@test("T-A1-59")
def t_a1_59(ctx: Ctx):
    """A1.8, A1.8a (0025 R3): for an image of this firmware and for a foreign image alike, a bad CRC gets
    53, a SHA-256 that differs gets 55 at VERIFY, other hardware gets 51 before anything is written."""
    s = secret(ctx)
    with updating(ctx, s) as u:
        run, other, ver, lay = facts(ctx, u)
        img = image(SMALL, seed=59)
        r = u.begin(pkg(img, newer(ver), other, hw=0x1234))
        ctx.eq("image for other hardware: 51", r["status"] if r else None, 51)
        ctx.eq("before anything is written: UPDATE_STATUS idle", (u.status() or {}).get("state"), 0)
        r = u.begin(pkg(img, newer(ver), other))
        if not ctx.eq("UPDATE_BEGIN accepted", r["status"] if r else None, 0):
            return
        st, at = u.blocks(img, bad_crc=1)
        ctx.eq("a block with a wrong CRC-32 gets 53", (st, at), (53, 1))
        ctx.eq("the bad block is not written: blocks received 1", (u.status() or {}).get("received"), 1)
        u.req("UPDATE_ABORT")
    with updating(ctx, s) as u:
        bad = header(len(img), hashlib.sha256(img + b"x").digest(), version=newer(ver), slot=other)
        r = u.begin(bad)
        if ctx.eq("UPDATE_BEGIN with a wrong SHA-256 in the header: accepted", r["status"] if r else None, 0):
            st, _ = u.blocks(img)
            ctx.eq("all blocks accepted", st, 0)
            r = u.req("UPDATE_VERIFY")
            ctx.eq("UPDATE_VERIFY with a hash that differs from the header: 55", r["status"] if r else None, 55)
            u.req("UPDATE_ABORT")
    if (ctx.endpoint.get("model") or {}).get("f1_gate") == "open":
        from .t_installer import foreign_59
        foreign_59(ctx)
    else:
        ctx.part("the foreign-image half: only with the F1 gate open (the reference model started with --f1 open; P-SYS-5)")


@test("T-A1-67")
def t_a1_67(ctx: Ctx):
    s = secret(ctx)
    activated = []
    with updating(ctx, s, restart_at_end=False) as u:
        run, other, ver, lay = facts(ctx, u)
        img = image(SMALL, seed=67)
        r = u.begin(pkg(img, newer(ver), run))
        ctx.eq(f"running in slot {run}: a package for slot {run} gets 63", r["status"] if r else None, 63)
        ctx.eq("and nothing is written", (u.status() or {}).get("state"), 0)
        img, hdr, newver = trial_package(ctx, other, ver, 67)
        st, step = u.full(img, hdr)
        if not ctx.eq(f"a package for slot {other}: accepted, transferred and verified", (st, step), (0, "verified")):
            return
        r = u.req("UPDATE_ACTIVATE", b"\x00")
        if ctx.eq("UPDATE_ACTIVATE: 0, not one-way", (r["status"], r["payload"][:1]) if r else None, (0, b"\x00")):
            activated.append(1)
    if not activated:
        with updating(ctx, s):
            return  # clean up the unfinished update with a RESTART
    time.sleep(0.3)
    wait_reachable(ctx, "UPDATE_ACTIVATE")
    with updating(ctx, s) as u:
        t = u.identify()
        ctx.eq("the trial boot runs the new slot (tag 23) with the new version (tag 4)", (t.get(23, b"")[:1], version_of(t)),
               (bytes([other]), newver))
        ctx.eq("IDENTIFY update state: trial boot (tag 10 = 1)", t.get(10), b"\x01")
        r = u.begin(pkg(image(SMALL, seed=68), newer(newer(ver)), run))
        ctx.eq("during the unconfirmed trial boot UPDATE_BEGIN gets 58", r["status"] if r else None, 58)
        from .core import radio_poll
        _, waited, capped = radio_poll(ctx, 20, lambda: u.identify().get(10) != b"\x01", clock=u.c.clock)
        t = u.identify()
        if capped and t.get(10) == b"\x01":
            ctx.part(f"'the trial image confirms itself' not judged: the wall cap ended the wait after {waited:.1f} s of "
                     "radio time, before 20 s (a slow host)")
            ctx.no_pass = True
            return
        ctx.eq("the trial image confirms itself (tag 10 = 0) and keeps running", (t.get(10), t.get(23, b"")[:1]), (b"\x00", bytes([other])))
        ctx.eq("the other slot holds the previous version (tag 5)", version_of(t, 5), ver)
        ctx.eq("tag 25 unchanged across the update (T-A1-79)", layout(t), lay)
    ctx.notes.append("write-failure part (status 55, log, running image and boot record unchanged) not run: needs flash.fault (v1.8)")


@test("T-A1-23")
def t_a1_23(ctx: Ctx):
    s = secret(ctx)
    with updating(ctx, s) as u, Host(ctx.net) as h:
        run, other, ver, lay = facts(ctx, u)
        h.start()
        h.recv(0.3)
        img = image(SMALL, seed=23)
        r = u.begin(pkg(img, newer(ver), other))
        if not ctx.eq("UPDATE_BEGIN accepted during a session", r["status"] if r else None, 0):
            return
        h.recv(0.1)
        streams = [p for p, d, _ in h.recv(0.3) if p in (1025, 1035)]
        ctx.eq("the session ended: no status or DDC0 packet after UPDATE_BEGIN", len(streams), 0)
        from .t_a2 import judge_spacing, netlog_start
        logged = netlog_start(ctx)
        reason10 = []
        e = Elapsed(0.6)  # host and radio time (the host-clock audit, 2 Dec)
        while e.more():
            h.keepalive()
            for p, d, t in h.recv(min(0.02, e.left()), PORT_REG):
                v = value(parse_regs(d), STREAM_STATUS)
                if v is not None and v & 0x7F == 10:
                    reason10.append((t, d))
        ctx.check("a run request is answered with STREAM_STATUS reason 10", bool(reason10), f"{len(reason10)} answers in 0.6 s")
        judge_spacing(ctx, "at most once per 100 ms", reason10, h.port, logged)
        ws = write_status(h.write([(TX_MODE_CLASS, 1)]))
        ctx.check("register writes get BUSY", any(r_ == "BUSY" for _, _, r_ in ws), str(ws))
        pr = h.cap_request(retry=True)
        ctx.check("CAP_REQUEST is still answered (A1.8; 0022 section 10)", bool(pr) and any(a == 0 for a, _ in pr[1:]),
                  f"{len(pr or [])} pairs")
        from .p2 import ARM_MAGIC, TX_ARM, TX_ARM_STATE
        ans = h.write([(TX_ARM, 0x12345678 ^ ARM_MAGIC)])
        st = value(ans, TX_ARM_STATE)
        ws = write_status(ans)
        ctx.check("an arm after UPDATE_BEGIN is not accepted: BUSY as every register write (B8.4), the arm state "
                  "not armed (MAINTENANCE cannot show over P2 behind BUSY; finding SF-28)",
                  any(r_ == "BUSY" for _, _, r_ in ws) and (st is None or st & 0xF == 0), f"{ws}, TX_ARM_STATE {st}")
        r = u.req("UPDATE_ABORT")
        ctx.eq("UPDATE_ABORT: 0, restart needed", (r["status"], r["payload"][:1]) if r else None, (0, b"\x01"))
        ws = write_status(h.write([(TX_MODE_CLASS, 1)]))
        ctx.check("after UPDATE_ABORT the state lasts: still BUSY", any(r_ == "BUSY" for _, _, r_ in ws), str(ws))
        h.running = False
    with Host(ctx.net) as h:
        h.start()
        h.recv(0.2)
        ws = write_status(h.write([(TX_MODE_CLASS, 1)]))
        ctx.check("after RESTART register writes work again (no BUSY)", not any(r_ == "BUSY" for _, _, r_ in ws), str(ws))
        h.stop()


@test("T-B8-10")
def t_b8_10(ctx: Ctx):
    s = secret(ctx)
    with updating(ctx, s) as u, Host(ctx.net) as a, Host(ctx.net) as b:
        run, other, ver, lay = facts(ctx, u)
        a.start()
        a.recv(0.2)
        r = u.begin(pkg(image(SMALL, seed=10), newer(ver), other))
        if ctx.eq("UPDATE_BEGIN accepted", r["status"] if r else None, 0):
            ws = write_status(b.write([(TX_MODE_CLASS, 1)]))
            ctx.check("during the update a non-owner's write gets BUSY, not NOT_OWNER (B8.4)",
                      [x for _, _, x in ws] == ["BUSY"], str(ws))
            u.req("UPDATE_ABORT")
        a.running = False


def armed_session(ctx, h: Host):
    from .t_mgmt import arm_once, tx_bit4
    if tx_bit4(h) != 1:
        from .t_cw import pending_reason
        raise Blocked(pending_reason(ctx))
    st = arm_once(ctx, h)
    if not ctx.eq("armed", None if st is None else st & 0xF, 1):
        raise Skip("arm not accepted")


@test("T-A1-05", "T-A1-33")
def t_a1_05(ctx: Ctx):
    """While armed: UPDATE_STATUS is answered with 0 and changes nothing; every other update
    command gets 50. The keyed case needs a key-down, not reachable with this test's set-up."""
    s = secret(ctx)
    from .t_b10_more import EmuKept, emu_limit
    from .t_radio_bodies import EMU_LIMIT_A
    emu_limit(ctx, EMU_LIMIT_A)
    with updating(ctx, s) as u, Host(ctx.net) as h:
        run, other, ver, lay = facts(ctx, u)
        if getattr(ctx, "kind", None) == "emulator":  # emu-keys: tb's simulated set and the arm sensors first
            from .t_b10_more import armed_owner
            armed_owner(ctx, h)
        else:
            armed_session(ctx, h)
        ka = EmuKept(ctx, h).start()
        img = image(SMALL, seed=5)
        h.keepalive()
        r = u.begin(pkg(img, newer(ver), other))
        ctx.eq("armed: UPDATE_BEGIN gets 50", r["status"] if r else None, 50)
        for cmd, p in (("UPDATE_BLOCK", struct.pack(">II", 0, 0) + img[:512]), ("UPDATE_VERIFY", b""),
                       ("UPDATE_ACTIVATE", b"\x00"), ("UPDATE_ABORT", b""), ("ROLLBACK", b"")):
            h.keepalive()
            r = u.req(cmd, p)
            ctx.eq(f"armed: {cmd} gets 50", r["status"] if r else None, 50)
        h.keepalive()
        r = u.c.req("UPDATE_STATUS")
        ctx.eq("armed: UPDATE_STATUS answered with 0", r["status"] if r else None, 0)
        from .p2 import TX_ARM_STATE
        st = value(h.write([(TX_ARM_STATE, 0)]), TX_ARM_STATE)
        ctx.eq("and the arm is unchanged", None if st is None else st & 0xF, 1)
        ka.stop()
        h.stop()
    ctx.notes.append("keyed part not run: needs a key-down (TX tests)")


def no_transfer_checks(ctx, u: Updater, when: str):
    img = image(600, seed=80)
    from .update import block_payload
    r = u.req("UPDATE_BLOCK", block_payload(0, img[:512]))
    ctx.eq(f"{when}: UPDATE_BLOCK gets 54", r["status"] if r else None, 54)
    r = u.req("UPDATE_BLOCK", block_payload(0, img[:512], crc=0x12345678))
    ctx.eq(f"{when}: UPDATE_BLOCK with a bad CRC also 54", r["status"] if r else None, 54)
    r = u.req("UPDATE_VERIFY")
    ctx.eq(f"{when}: UPDATE_VERIFY gets 55", r["status"] if r else None, 55)
    r = u.req("UPDATE_ACTIVATE", b"\x00")
    ctx.eq(f"{when}: UPDATE_ACTIVATE gets 55", r["status"] if r else None, 55)
    r = u.req("UPDATE_BLOCK", b"\x00\x00")
    ctx.eq(f"{when}: a malformed UPDATE_BLOCK payload gets 17", r["status"] if r else None, 17)
    st = u.status()
    ctx.eq(f"{when}: nothing written, UPDATE_STATUS idle", (st or {}).get("state"), 0)


def abort_no_state(ctx, u: Updater, when: str):
    """UPDATE_ABORT with no update state (0074): 0 with "restart needed" 0, and nothing changes."""
    with Host(ctx.net) as h:
        h.start()
        h.recv(0.3)
        n0 = last_log_seq(u)
        r = u.req("UPDATE_ABORT")
        ctx.eq(f"{when}: UPDATE_ABORT with no update state: 0, restart needed 0", (r["status"], r["payload"]) if r else None, (0, b"\x00"))
        ctx.check(f"{when}: it is logged", bool(logs_since(u, n0)), "no new log entry")
        ctx.eq(f"{when}: UPDATE_STATUS idle", (u.status() or {}).get("state"), 0)
        got = []
        for _ in range(10):  # the same session: status packets go on without a new start
            h.keepalive()
            got = [p for p, _, _ in h.recv(0.3) if p == 1025]
            if got:
                break
        ctx.check(f"{when}: the P2 session goes on (status packets)", bool(got), "none in 3 s")
        ss = value(h.write([(STREAM_STATUS, 0)]), STREAM_STATUS)
        ctx.check(f"{when}: no stream stopped for an update (STREAM_STATUS DDC0 reason not 10)", ss is not None and ss & 0x7F != 10, f"{ss}")
        h.stop()


@test("T-A1-80", whole=True)
def t_a1_80(ctx: Ctx):
    """A1.8 "No transfer in progress" (0063, 0074): after a restart, after UPDATE_ABORT and after an
    activation; UPDATE_ABORT with no update state."""
    s = secret(ctx)
    with updating(ctx, s):
        pass  # a RESTART: no UPDATE_BEGIN since the start
    with updating(ctx, s, restart_at_end=False) as u:
        abort_no_state(ctx, u, "after a restart")
        if "time.advance" in ctx.endpoint.get("fixtures", []):
            up0 = uptime_s(u)
            advance(ctx, 605)
            up = uptime_s(u)
            ctx.check("no restart 10 min after that UPDATE_ABORT (uptime goes on)", None not in (up0, up) and up >= up0 + 600,
                      f"uptime {up0} -> {up} s")
        else:
            ctx.part("'no restart after 10 min' not run: no time.advance")
    with updating(ctx, s) as u:
        no_transfer_checks(ctx, u, "after a restart")
        run, other, ver, lay = facts(ctx, u)
        img = image(SMALL, seed=81)
        r = u.begin(pkg(img, newer(ver), other))
        if ctx.eq("UPDATE_BEGIN accepted", r["status"] if r else None, 0):
            u.req("UPDATE_ABORT")
            no_transfer_checks(ctx, u, "after UPDATE_ABORT")
    activated = []
    with updating(ctx, s, restart_at_end=False) as u:
        run, other, ver, lay = facts(ctx, u)
        img, hdr, _ = trial_package(ctx, other, ver, 82)
        st, step = u.full(img, hdr)
        if ctx.eq("a complete transfer for the activation part", (st, step), (0, "verified")):
            r = u.req("UPDATE_ACTIVATE", b"\x00")
            if r and r["status"] == 0:
                activated.append(1)
    if not activated:
        with updating(ctx, s):
            return
    time.sleep(0.3)
    wait_reachable(ctx, "UPDATE_ACTIVATE")
    with updating(ctx, s, restart_at_end=False) as u:
        trial = u.identify().get(10) == b"\x01"
        if trial:
            abort_no_state(ctx, u, "in a trial image before confirmation")
        else:
            ctx.part("UPDATE_ABORT in a trial image: it had confirmed itself before it was reached")
        no_transfer_checks(ctx, u, "after the restart that an activation causes")
        # let the trial confirm itself, not left half-way
        w0, t0 = time.monotonic(), u.c.clock.now()
        while (time.monotonic() - w0 < 20 or (u.c.clock.emu and time.monotonic() - w0 < 240 and u.c.clock.now() - t0 < 20)) \
                and u.identify().get(10) == b"\x01":
            time.sleep(0.5)
        if trial:
            ctx.eq("the trial confirms as usual (tag 10 = 0)", u.identify().get(10), b"\x00")


@test("T-A1-81")
def t_a1_81(ctx: Ctx):
    """A1.8 "Unreadable or unsupported header" (0063)."""
    s = secret(ctx)
    with updating(ctx, s) as u:
        run, other, ver, lay = facts(ctx, u)
        img = image(SMALL, seed=83)
        sha = hashlib.sha256(img).digest()
        r = u.begin(header(len(img), sha, version=newer(ver), slot=other, magic=0x12345678))
        ctx.eq("wrong magic: 17", r["status"] if r else None, 17)
        r = u.begin(header(len(img), sha, version=newer(ver), slot=other, hver=2))
        ctx.eq("header version 2: 17", r["status"] if r else None, 17)
        ctx.eq("and nothing changes: UPDATE_STATUS idle", (u.status() or {}).get("state"), 0)
        r = u.begin(header(len(img), sha, version=newer(ver), slot=other, component=2))
        ctx.eq("readable header, component 2: 56", r["status"] if r else None, 56)
        r = u.begin(header(len(img), sha, version=newer(ver), slot=other, component=2, hw=HW_ID + 1))
        ctx.eq("component 2 and the wrong hardware id: 51 (51 comes before 56)", r["status"] if r else None, 51)
        ctx.eq("nothing changed: UPDATE_STATUS idle", (u.status() or {}).get("state"), 0)


# ---------------- phase 2: the 10-minute rule and the trial rollback ----------------
ADVANCE_WALL = lambda s: 2 * s + 180  # wall seconds allowed for a time.advance of s radio seconds (advance())


ALIVE_STEP_S = 300  # the longest advance in one go on the emulator with sensor.set (half P-SEN-2's 600 s)


def advance(ctx, s: float):
    """time.advance of s seconds (advance_once). On the emulator with sensor.set, an advance longer than ALIVE_STEP_S
    goes in steps of at most ALIVE_STEP_S. Between the steps there is one sensors_alive call, outside any step, and its
    radio time is noted. So no PA temperature or supply word reads stuck past P-SEN-2's detection time (600 s in tb's
    simulated set; Table A3-2). In T-A3-81 on 1594966a-emu-keys (tb 1c2995dd, emu a381f), FAULT_CODE 9 came 602.8 s
    after both words were set once. Every row gets a new boot on the emulator (emu, 20 Dec), so only a row whose own
    radio time passes 600 s after the last set needs this. A row that times a restart counts the s seconds of the steps; the calls between them pass
    little radio time, and the note gives it."""
    from .t_emu_a3 import alive_here, sensors_alive
    if s <= ALIVE_STEP_S or not alive_here(ctx):
        advance_once(ctx, s)
        return
    obs = "hw.observe" in ctx.endpoint.get("fixtures", [])
    left, steps, at = s, [], []
    while left > ALIVE_STEP_S:
        advance_once(ctx, ALIVE_STEP_S)
        steps.append(ALIVE_STEP_S)
        left -= ALIVE_STEP_S
        t0 = (ctx.fixture("hw.observe") or {}).get("t_us") if obs else None
        sensors_alive(ctx)
        t1 = (ctx.fixture("hw.observe") or {}).get("t_us") if obs else None
        at.append(f"{t0} to {t1} us" if t0 is not None and t1 is not None else "radio time not read")
    if left > 0:
        advance_once(ctx, left)
        steps.append(left)
    ctx.notes.append(f"time.advance {s:g} s in {len(steps)} steps ({', '.join(f'{x:g}' for x in steps)} s); the "
                     f"sensor words stepped between them (sensors_alive) at {'; '.join(at)}")


def advance_once(ctx, s: float):
    """time.advance: s seconds of radio time pass; the bench sends nothing meanwhile and the
    answer comes when they have passed. Wall time allowed: ADVANCE_WALL(s) = 2 s + 180 s: twice the radio time (a loaded
    host runs the image at about half speed or less while it is busy) plus 180 s for the fixed costs (a restart inside a
    short step under host load took 121.6 s in run 6ef35ed; an 11 s advance took 136.6 s in the count of fw 9b9011f,
    passing on rerun). Where hw.observe is offered, the emulated time before and after is read, and an answer
    that came before s seconds of radio time passed is noted."""
    obs = "hw.observe" in ctx.endpoint.get("fixtures", []) and not is_model(ctx.endpoint)
    t0 = (ctx.fixture("hw.observe") or {}).get("t_us") if obs else None
    w0 = time.monotonic()
    ctx.fixture("time.advance", _timeout=ADVANCE_WALL(s), us=int(s * 1e6))
    time.sleep(0.05)  # a tick of the model at the new time
    if t0 is not None:
        t1 = (ctx.fixture("hw.observe") or {}).get("t_us")
        if t1 is not None and t1 >= t0 and t1 - t0 < s * 1e6 - 1000:
            ctx.notes.append(f"time.advance {s:g} s answered after {(t1 - t0) / 1e6:.3f} s of radio time "
                             f"({time.monotonic() - w0:.1f} s wall)")


def uptime_s(u: Updater) -> float | None:
    v = u.identify().get(16, b"")
    return struct.unpack(">I", v)[0] / 1000 if len(v) == 4 else None


def logs_since(u: Updater, n0: int) -> list[str]:
    from .mgmt import read_log
    return [e[2] for e in read_log(u.c) if e[0] > n0]


def run_log(u: Updater, n0: int, power_cycled: bool) -> list[str]:
    """The log texts of the run after a start: after a power cycle the whole log, since a power-on loses the
    log and numbers its entries from 0 again (A1.7 "Kept over a reset", T-A1-91), so the entries after a
    sequence number read before it say nothing; after any other reset the entries after n0."""
    from .mgmt import read_log
    return [e[2] for e in read_log(u.c)] if power_cycled else logs_since(u, n0)


def last_log_seq(u: Updater) -> int:
    from .mgmt import read_log
    return max([e[0] for e in read_log(u.c)], default=-1)


def rx_works(ctx) -> bool:
    """A session gets status packets (every 50 ms of radio time; an emulator may run slower)."""
    with Host(ctx.net) as h:
        h.start()
        got = []
        for _ in range(10):
            got = [p for p, _, _ in h.recv(0.3) if p == 1025]
            if got:
                break
            h.keepalive()
        h.stop()
        return bool(got)


def expect_restart_at(ctx, u: Updater, label: str, total_s: float, already_s: float):
    """Advance to 5 s before total_s (still in the update state), then past it (restarted)."""
    advance(ctx, total_s - 5 - already_s)
    up = uptime_s(u)
    ctx.check(f"{label}: no restart before {total_s:.0f} s - 5 s (uptime goes on)", up is not None and up >= total_s - 6,
              f"uptime {up} s")
    advance(ctx, 10)
    wait_reachable(ctx, label)
    up = uptime_s(u)
    ctx.check(f"{label}: restarted into the running image by {total_s:.0f} s + 5 s (uptime restarted)", up is not None and up < 30,
              f"uptime {up} s")


def need_clock(ctx):
    ctx.need("time.advance")


@test("T-A1-46")
def t_a1_46(ctx: Ctx):
    """A1.8: after UPDATE_ABORT, and after UPDATE_VERIFY without UPDATE_ACTIVATE, with only
    UPDATE_STATUS for 10 min: restart into the running image, logged, RX works afterwards."""
    need_clock(ctx)
    s = secret(ctx)
    for case in ("UPDATE_ABORT", "UPDATE_VERIFY without UPDATE_ACTIVATE"):
        with updating(ctx, s, restart_at_end=False) as u:
            run, other, ver, lay = facts(ctx, u)
            img = image(SMALL, seed=46)
            if case == "UPDATE_ABORT":
                r = u.begin(pkg(img, newer(ver), other))
                ok = r is not None and r["status"] == 0 and u.req("UPDATE_ABORT")["status"] == 0
            else:
                gimg, ghdr, _ = good_package(ctx, other, ver, 46)
                ok = u.full(gimg, ghdr) == (0, "verified")
            if not ctx.check(f"{case}: set up", ok, "the update could not be started"):
                continue
            n0 = last_log_seq(u)
            for _ in range(3):
                u.status()  # only UPDATE_STATUS, which does not restart the timer
            expect_restart_at(ctx, u, f"after {case}", 600, 0)
            ctx.check(f"after {case}: logged", bool(logs_since(u, n0)), "no new log entry")
        ctx.check(f"after {case}: RX works afterwards", rx_works(ctx), "no status packet")


@test("T-A1-82")
def t_a1_82(ctx: Ctx):
    """A1.8 "What restarts the timer", "After UPDATE_ABORT" (0063 addendum)."""
    need_clock(ctx)
    s = secret(ctx)
    from .update import block_payload
    with updating(ctx, s, restart_at_end=False) as u:
        run, other, ver, lay = facts(ctx, u)
        img = image(SMALL, seed=82)
        r = u.begin(pkg(img, newer(ver), other))
        if not ctx.eq("UPDATE_BEGIN accepted", r["status"] if r else None, 0):
            return
        r = u.req("UPDATE_ABORT")
        ctx.eq("UPDATE_ABORT: 0", r["status"] if r else None, 0)
        n0 = last_log_seq(u)
        strays = [("UPDATE_BLOCK", block_payload(0, img[:512]), 54), ("UPDATE_VERIFY", b"", 55),
                  ("UPDATE_ACTIVATE", b"\x00", 55), ("UPDATE_BEGIN", None, 58), ("ROLLBACK", b"", 58),
                  ("UPDATE_ABORT", b"", 0)]
        got = []
        for i in range(9):  # every 60 s, up to 9 min after the reply to UPDATE_ABORT
            advance(ctx, 60)
            cmd, p, want = strays[i % len(strays)]
            r = u.begin(pkg(img, newer(ver), other)) if cmd == "UPDATE_BEGIN" else u.req(cmd, p)
            got.append((cmd, r["status"] if r else None, want))
        ctx.all_of("after UPDATE_ABORT the stray commands get 54, 55, 55, 58, 58, 0", got, lambda x: x[1] == x[2])
        ctx.eq("UPDATE_STATUS stays idle", (u.status() or {}).get("state"), 0)
        expect_restart_at(ctx, u, "strays every 60 s after UPDATE_ABORT", 600, 540)
        ctx.check("logged", bool(logs_since(u, n0)), "no new log entry")
    ctx.check("RX works afterwards", rx_works(ctx), "no status packet")
    # a RESTART after 2 min restarts at once
    with updating(ctx, s, restart_at_end=False) as u:
        run, other, ver, lay = facts(ctx, u)
        r = u.begin(pkg(img, newer(ver), other))
        if ctx.eq("UPDATE_BEGIN accepted (RESTART case)", r["status"] if r else None, 0):
            u.req("UPDATE_ABORT")
            advance(ctx, 120)
            r = u.req("RESTART")
            ctx.eq("RESTART 2 min after UPDATE_ABORT: 0", r["status"] if r else None, 0)
            time.sleep(0.2)
            wait_reachable(ctx, "RESTART")
            up = uptime_s(u)
            ctx.check("restarted at once (uptime restarted)", up is not None and up < 30, f"uptime {up} s")
    # during a transfer, a block refused with 53 every 60 s does not delay the abandonment
    with updating(ctx, s, restart_at_end=False) as u:
        run, other, ver, lay = facts(ctx, u)
        r = u.begin(pkg(img, newer(ver), other))
        if ctx.eq("UPDATE_BEGIN accepted (refused-block case)", r["status"] if r else None, 0):
            bad = []
            for _ in range(9):
                advance(ctx, 60)
                r = u.req("UPDATE_BLOCK", block_payload(0, img[:512], crc=0xDEADBEEF))
                bad.append(r["status"] if r else None)
            ctx.all_of("the bad blocks get 53", bad, lambda x: x == 53)
            expect_restart_at(ctx, u, "a block refused with 53 every 60 s", 600, 540)


def activate_new(ctx, s, seed: int, net_down: bool = False):
    """A complete update into the other slot and its activation; (old slot, new slot, old
    version, new version) or None. With net_down on an emulator (ch394.silent) the trial never
    answers, so this does not wait for it: the caller uses trial_rolls_back()."""
    ctx.__dict__["_upd_fail"] = ""
    silent = False
    with updating(ctx, s, restart_at_end=False) as u:
        run, other, ver, lay = facts(ctx, u)
        if net_down:
            # the trial keeps its network down: on an emulator a CH394 that stays silent for the next
            # boot only (UP-05: "no CH394 answer"); trial.sim on the reference model (net_down_way)
            if net_down_way(ctx.endpoint.get("fixtures", [])) == "trial.sim":
                ctx.fixture("trial.sim", network_down=True)
            else:
                ctx.need("ch394.silent")
                silent = True
        img, hdr, newver = trial_package(ctx, other, ver, seed)
        st, step = u.full(img, hdr)
        if (st, step) != (0, "verified"):
            ctx.__dict__["_upd_fail"] = u.said(step, st)
            return None
        r = None
        if silent:
            ctx.fixture("ch394.silent", boots=1)  # the next start only: the trial's
        try:
            r = u.req("UPDATE_ACTIVATE", b"\x00")
        finally:
            if silent and not (r and r["status"] == 0):  # no trial started: not left for the next reset
                ctx.fixture("ch394.silent", boots=0)
        if not r or r["status"] != 0:
            ctx.__dict__["_upd_fail"] = u.said("UPDATE_ACTIVATE", r["status"] if r else None)
            return None
        ctx.__dict__["_activated_at"] = u.c.clock
        ctx.__dict__["_activated_t"] = u.c.clock.now()
        ctx.__dict__["_activated_t_us"] = observe_us(ctx)  # raw emulated time: the clock of sock.log
    if silent:
        return run, other, ver, newver
    time.sleep(0.3)
    wait_reachable(ctx, "UPDATE_ACTIVATE")
    return run, other, ver, newver


def trial_rolls_back(ctx, what: str = "trial rollback"):
    """The trial cannot confirm itself: its 60 s limit passes, it resets, and the previous image
    starts and reaches the network (a boot and the power-on address exchange, so more than 60 s).
    On an emulator: the start of the previous image, in radio time since the activation reply
    (the time now less its uptime), is not before the 60 s limit."""
    advance(ctx, 65)
    wait_reachable(ctx, what, limit_s=40)
    clock = ctx.__dict__.get("_activated_at")
    if clock is not None and clock.emu:
        with Mgmt(ctx.net) as c:
            c.clock = clock
            up = uptime_s(Updater(c, b""))
            t = clock.now() - ctx.__dict__["_activated_t"]
        if up is not None:
            # uptime counts from the image's own start, about 0.2 s after the reset
            ctx.check(f"{what}: not before 60 s after the trial's start (radio time)", t - up >= 59.0,
                      f"the previous image started {t - up:.1f} s after the activation reply")


def rollback_logged(ctx, u: Updater, slot: int):
    """The boot stage's rollback line in the running run's log (0068), after its start entry."""
    from .mgmt import read_log
    texts = [e[2] for e in read_log(u.c)]
    k = [i for i, x in enumerate(texts) if x.startswith("start after ")]
    want = f"boot: rollback to slot {'AB'[slot - 1]} (trial not confirmed)"
    ctx.check(f"the rollback is logged: '{want}' after the start entry", bool(k) and want in texts[k[-1]:], f"{texts[-5:]}")


TRIAL_JUDGED_BELOW_S = 9.5  # s: under the 10 s of network up (0044), with 0.5 s for the IDENTIFY
CONFIRMED_AFTER_S = 11.0  # s of network up: "at least 10 s" (0044), with 1 s for the boot record write


def trial_step(up: float | None) -> float | None:
    """'Still a trial': the seconds to advance before judging it (0 at once; up to 8 s where the radio was reached
    early), or None where it cannot be judged (the time unknown or not under TRIAL_JUDGED_BELOW_S). `up`: the
    seconds with the network up, or, without sock.log, the uptime (the network up at the start at the earliest)."""
    if up is None or up >= TRIAL_JUDGED_BELOW_S:
        return None
    return 8 - up if up < 7.5 else 0.0


def observe_us(ctx) -> int | None:
    """hw.observe t_us now (emulated time), or None where not offered."""
    if "hw.observe" not in ctx.endpoint.get("fixtures", []) or is_model(ctx.endpoint):
        return None
    try:
        return (ctx.fixture("hw.observe") or {}).get("t_us")
    except (Skip, Blocked):
        return None


def network_up_us(sock: list[dict], after_us: int | None) -> int | None:
    """The network up of the trial (0044: the management socket open), from sock.log (pure): the first OPEN of
    port 7251 in the last boot at or after after_us (the UPDATE_ACTIVATE reply; a commanded reset is not a new
    boot in sock.log). Later OPENs of 7251 are the ends of borrows (0041). None if there is none."""
    if not sock or after_us is None:
        return None
    boot = max(e.get("boot", 0) for e in sock)
    t = [e["t_us"] for e in sock if e.get("boot", 0) == boot and e.get("action") == "OPEN" and e.get("port") == 7251
         and e["t_us"] >= after_us]
    return min(t) if t else None


def net_up_offered(ctx) -> bool:
    fx = ctx.endpoint.get("fixtures", [])
    return "sock.log" in fx and "hw.observe" in fx and not is_model(ctx.endpoint)


def trial_confirms(ctx, u: Updater, a, counted: bool):
    """T-A1-68 / T-A1-09, the confirm case: 'still a trial' under 9.5 s with the network up, 'confirmed' after 11 s.
    Counted from the trial's network up (`counted`: sock.log started before the activate, and hw.observe): the
    first OPEN of 7251 after the UPDATE_ACTIVATE reply, against the hw.observe stamp right after each IDENTIFY
    reply; without them from the start (the uptime, tag 16), the network up at the start at the earliest."""
    if counted:
        from .t_mgmt import sock_log_read
        t = u.identify()
        stamp = observe_us(ctx)
        open_us = network_up_us(sock_log_read(ctx, judge=False), ctx.__dict__.get("_activated_t_us"))
        if open_us is None or stamp is None:
            ctx.part(f"'still a trial' and 'confirmed after 10 s', counted from the network up: no OPEN of 7251 in "
                     f"sock.log after the UPDATE_ACTIVATE reply at {ctx.__dict__.get('_activated_t_us')} us (stamp {stamp})")
            ctx.no_pass = True
            ctx.notes.append("the trial's network up not found in sock.log: neither trial check is judged")
            return
        up = (stamp - open_us) / 1e6
        step = trial_step(up)
        if step:
            advance(ctx, step)
            t, stamp = u.identify(), observe_us(ctx)
            up = (stamp - open_us) / 1e6 if stamp is not None else None
        seen = f"7251 OPEN at {open_us / 1e6:.3f} s, hw.observe after the IDENTIFY reply at " \
               f"{(stamp or 0) / 1e6:.3f} s (sock.log, hw.observe)"
        if up is not None and up < TRIAL_JUDGED_BELOW_S:
            ctx.check(f"{up:.1f} s with the network up: still a trial (tag 10 = 1)", t.get(10) == b"\x01",
                      f"tag 10 {t.get(10)!r}; {seen}")
        elif up is None:  # hw.observe gave no stamp after the advance: the check cannot be placed in time
            ctx.part(f"'still a trial before 10 s with the network up' not judged: hw.observe gave no time after the "
                     f"advance; 7251 OPEN at {open_us / 1e6:.3f} s (sock.log)")
            ctx.no_pass = True
        else:
            ctx.notes.append(f"'still a trial before 10 s with the network up' not judged: {up} s; {seen}")
        now = observe_us(ctx)
        left = CONFIRMED_AFTER_S - ((now - open_us) / 1e6 if now is not None else 0.0)
        if left > 0:
            advance(ctx, left)
        t, stamp = u.identify(), observe_us(ctx)
        ctx.check(f"after {CONFIRMED_AFTER_S:g} s with the network up: confirmed (tag 10 = 0), the new slot runs",
                  (t.get(10), t.get(23, b"")[:1]) == (b"\x00", bytes([a[1]])),
                  f"tag 10 {t.get(10)!r}, tag 23 {t.get(23, b'')[:1]!r}; 7251 OPEN at {open_us / 1e6:.3f} s, "
                  f"hw.observe after the IDENTIFY reply at {(stamp or 0) / 1e6:.3f} s")
        return
    # without sock.log: any uptime under 10 s is before 10 s of network up; the network came up at the latest
    # when the radio was reached, so it is confirmed 11 s from here
    up = uptime_s(u)
    step = trial_step(up)
    t = {}
    if step is not None:
        if step:
            advance(ctx, step)
        t, up = u.identify(), uptime_s(u)
    if step is not None and up is not None and up < TRIAL_JUDGED_BELOW_S:
        ctx.eq(f"{up:.1f} s after start: still a trial (tag 10 = 1)", t.get(10), b"\x01")
    else:
        ctx.notes.append(f"reached {up} s after the trial's start: 'still a trial before 10 s' not judged")
    advance(ctx, CONFIRMED_AFTER_S)
    t = u.identify()
    ctx.eq("after 10 s with the network up: confirmed (tag 10 = 0), the new slot runs", (t.get(10), t.get(23, b"")[:1]),
           (b"\x00", bytes([a[1]])))


@test("T-A1-68", "T-A1-09")
def t_a1_68(ctx: Ctx):
    """0044: a trial image that meets the criterion confirms itself after 10 s without a host; one
    that keeps its network down rolls back after 60 s through a commanded reset; one that resets
    before confirming starts the previous image at the next start; each rollback is logged."""
    need_clock(ctx)
    s = secret(ctx)
    # confirms itself after 10 s with the network up, without a host
    counted = net_up_offered(ctx)
    if counted:
        ctx.fixture("sock.log", action="start")
    a = activate_new(ctx, s, 681)
    if ctx.check("update activated (confirm case)", a is not None, ctx.__dict__.get("_upd_fail") or "the update did not complete"):
        with updating(ctx, s, restart_at_end=False) as u:
            trial_confirms(ctx, u, a, counted)
    # keeps its network down: rolls back after 60 s
    a = activate_new(ctx, s, 682, net_down=True)
    if ctx.check("update activated (network-down case)", a is not None, ctx.__dict__.get("_upd_fail") or "the update did not complete"):
        modelled = net_down_way(ctx.endpoint.get("fixtures", [])) == "trial.sim"  # the model's trial still answers
        n0 = None
        if modelled:
            with updating(ctx, s, restart_at_end=False) as u:
                n0 = last_log_seq(u)
                advance(ctx, 55)
                ctx.eq("55 s after start: still the trial in the new slot", (u.identify().get(10), u.identify().get(23, b"")[:1]),
                       (b"\x01", bytes([a[1]])))
                advance(ctx, 10)
                wait_reachable(ctx, "trial rollback")
        else:  # the trial has no network at all: the previous image answers after 60 s and a boot
            trial_rolls_back(ctx)
        with updating(ctx, s, restart_at_end=False) as u:
            t = u.identify()
            ctx.eq("after 60 s: rolled back (tag 10 = 2), the previous slot and version run",
                   (t.get(10), t.get(23, b"")[:1], version_of(t)), (b"\x02", bytes([a[0]]), a[2]))
            rollback_logged(ctx, u, a[0])
    # a class 2 fault (a safe-state pin forced, TX_PATH_NOT_BLOCKED): not confirmed, rolls back (class2_way)
    way = class2_way(ctx.endpoint.get("fixtures", []))
    if way == "trial.sim":
        ctx.fixture("trial.sim", class2_fault=True)
        a = activate_new(ctx, s, 684)
        if ctx.check("update activated (class 2 case)", a is not None, ctx.__dict__.get("_upd_fail") or "the update did not complete"):
            with updating(ctx, s, restart_at_end=False) as u:
                advance(ctx, 30)
                ctx.eq("30 s after start with a class 2 fault: still not confirmed", u.identify().get(10), b"\x01")
                advance(ctx, 35)
                wait_reachable(ctx, "trial rollback (class 2)")
                t = u.identify()
                ctx.eq("after 60 s: rolled back to the previous slot and version", (t.get(10), t.get(23, b"")[:1], version_of(t)),
                       (b"\x02", bytes([a[0]]), a[2]))
    elif way == "gpio.force":
        # a safe-state pin forced away from its HIS 85 level during the trial (PF4 held at 1)
        a = activate_new(ctx, s, 684)
        if ctx.check("update activated (class 2 case)", a is not None, ctx.__dict__.get("_upd_fail") or "the update did not complete"):
            with updating(ctx, s, restart_at_end=False) as u:
                ctx.fixture("gpio.force", pin="PF4", level=0, target="idr")  # the pin level (A3.6b item 2; 0066)
                try:
                    advance(ctx, 30)
                    ctx.eq("30 s after start with PF4 forced low: still not confirmed", u.identify().get(10), b"\x01")
                    advance(ctx, 35)
                    wait_reachable(ctx, "trial rollback (class 2)")
                    t = u.identify()
                    ctx.eq("after 60 s: rolled back to the previous slot and version", (t.get(10), t.get(23, b"")[:1], version_of(t)),
                           (b"\x02", bytes([a[0]]), a[2]))
                finally:
                    ctx.fixture("gpio.force", pin="PF4", level=None, target="idr")
        ctx.notes.append("the class 2 fault code (FAULT_CODE 16) is not judged here: A3.5 tests; what 'a safe-state pin forced' "
                         "means (pin level or output register) is asked of the spec session (SF-29)")
    else:
        ctx.notes.append("class 2 case not run: neither trial.sim nor gpio.force offered")
    # resets before confirming: the previous image at the next start
    a = activate_new(ctx, s, 683)
    if ctx.check("update activated (reset case)", a is not None, ctx.__dict__.get("_upd_fail") or "the update did not complete"):
        ctx.need("power.cycle")
        with updating(ctx, s, restart_at_end=False) as u:
            n0 = last_log_seq(u)
            ctx.fixture("power.cycle")
            wait_reachable(ctx, "power cycle during the trial")
            t = u.identify()
            ctx.eq("a power loss before confirmation: the previous slot and version at the next start (tag 10 = 2)",
                   (t.get(10), t.get(23, b"")[:1], version_of(t)), (b"\x02", bytes([a[0]]), a[2]))
            rollback_logged(ctx, u, a[0])


def net_down_way(fixtures) -> str | None:
    """A trial whose network stays down: ch394.silent wherever offered (an emulator: the trial answers nothing), else
    trial.sim {network_down} (the reference model, whose trial still answers on the management port); None: neither.
    trial.sim is never asked for network_down where ch394.silent is offered (emu, 6 Dec 2026)."""
    if "ch394.silent" in fixtures:
        return "ch394.silent"
    return "trial.sim" if "trial.sim" in fixtures else None


def class2_way(fixtures) -> str | None:
    """T-A1-68's class 2 case: gpio.force where offered (an emulator: the safe-state pin itself, PF4 at its pin level),
    else trial.sim's class2_fault (the reference model); None: neither."""
    if "gpio.force" in fixtures:
        return "gpio.force"
    return "trial.sim" if "trial.sim" in fixtures else None


def failed_trial_after_rollback(ctx, s: bytes) -> bool:
    """T-A1-84: a second ROLLBACK starts an image that fails to confirm itself: back to the image that sent ROLLBACK,
    and the failed trial's slot keeps tag 9 = 1 (0064, 0067). The trial that cannot confirm: trial.sim on the reference
    model (its trial still answers); on an emulator a CH394 silent for the next start only (ch394.silent boots 1), so
    the started image never answers. False where neither is offered (a note)."""
    way = net_down_way(ctx.endpoint.get("fixtures", []))
    sim = way == "trial.sim"
    if way is None:
        ctx.notes.append("failed-trial part not run: no trial.sim or ch394.silent")
        return False
    with updating(ctx, s, restart_at_end=False) as u:
        run, other, ver, lay = facts(ctx, u)
        if sim:
            ctx.fixture("trial.sim", network_down=True)
        else:
            ctx.fixture("ch394.silent", boots=1)  # the next start only: the image ROLLBACK starts
        r = u.req("ROLLBACK")
        ctx.eq("a second ROLLBACK replies 0", r["status"] if r else None, 0)
    time.sleep(0.3)
    if sim:
        wait_reachable(ctx, "ROLLBACK")
    advance(ctx, 65)
    wait_reachable(ctx, "trial rollback after ROLLBACK", limit_s=40)
    with updating(ctx, s, restart_at_end=False) as u:
        t = u.identify()
        ctx.eq("the started image did not confirm: back to the image that sent ROLLBACK (tag 23)", t.get(23, b"")[:1], bytes([run]))
        ctx.eq("the failed trial: tag 10 = 2 (rolled back), and its slot keeps tag 9 = 1 (integrity; 0067)",
               (t.get(10), t.get(9, b"..")[1:2]), (b"\x02", b"\x01"))
    return True


def aborted_staging_part(ctx, s: bytes) -> None:
    """T-A1-84: the other slot at 0 after an aborted staging (A1.8 tag 9), then ROLLBACK 55 and nothing changes. The
    staging and its abort are checked first, so that a refused UPDATE_BEGIN shows as itself (count of f5e9e47); one
    block is written before the abort, so that the slot has had its first erase (count of fw 02e69e16)."""
    with updating(ctx, s) as u:
        run, other, ver, lay = facts(ctx, u)
        t = u.identify()
        img = image(SMALL, seed=842)
        r = u.begin(pkg(img, newer(ver), other))
        # the staging must start for the other slot to read 0 (A1.8 tag 9: "from the first erase of UPDATE_BEGIN, and
        # after UPDATE_ABORT"); a refusal is its own failure, not a tag 9 one (count of f5e9e47)
        st = r["status"] if r else None
        if not ctx.check("the staging into the other slot starts: UPDATE_BEGIN replies 0", st == 0,
                         f"got {st}, want 0; before it IDENTIFY tag 10 = {t.get(10)!r}, tag 9 = {t.get(9)!r}"):
            return
        from .update import block_payload
        # one block first: A1.8 gives tag 9 = 0 "from the first erase of UPDATE_BEGIN"; a firmware that erases at the
        # first block leaves the slot whole after a begin and an abort alone (count of fw 02e69e16: tag 9 stayed 1)
        b = u.req("UPDATE_BLOCK", block_payload(0, img[:512]))
        if not ctx.eq("the first block written into the other slot: UPDATE_BLOCK replies 0", b["status"] if b else None, 0):
            return
        a = u.req("UPDATE_ABORT")
        if not ctx.eq("UPDATE_ABORT replies 0", a["status"] if a else None, 0):
            return
    with updating(ctx, s, restart_at_end=False) as u:
        t = u.identify()
        ctx.eq("after an aborted staging the other slot reports tag 9 = 0", t.get(9, b"..")[1:2], b"\x00")
        r = u.req("ROLLBACK")
        ctx.eq("with the other slot at 0: 55 and nothing changes", (r["status"] if r else None, u.identify().get(23, b"")[:1]),
               (55, bytes([run])))
    ctx.notes.append("the other slot empty: only on a fresh radio; armed (50): T-A1-05")


@test("T-A1-84")
def t_a1_84(ctx: Ctx):
    """A1.8 "ROLLBACK" (0064)."""
    need_clock(ctx)
    s = secret(ctx)
    a = activate_new(ctx, s, 841)  # so that the other slot holds a good image
    if not ctx.check("an update installed (the other slot holds a good image)", a is not None, ctx.__dict__.get("_upd_fail") or "the update did not complete"):
        return
    with updating(ctx, s, restart_at_end=False) as u:
        r = u.req("ROLLBACK")
        ctx.eq("during the trial boot: 58", r["status"] if r else None, 58)
        advance(ctx, 11)
        ctx.eq("confirmed", u.identify().get(10), b"\x00")
        ctx.eq("tag 9: the other slot checks good", u.identify().get(9, b"..")[1:2], b"\x01")
        n0 = last_log_seq(u)
        r = u.req("ROLLBACK")
        ctx.eq("ROLLBACK replies 0", r["status"] if r else None, 0)
    time.sleep(0.3)
    wait_reachable(ctx, "ROLLBACK")
    with updating(ctx, s, restart_at_end=False) as u:
        t = u.identify()
        ctx.eq("it starts the other image as a trial (tag 23, tag 10 = 1, its version)",
               (t.get(23, b"")[:1], t.get(10), version_of(t)), (bytes([a[0]]), b"\x01", a[2]))
        texts = logs_since(u, n0)
        frm, to = "AB"[a[1] - 1], "AB"[a[0] - 1]
        ctx.check(f"logged: 'rollback commanded: slot {frm} <version> to slot {to} <version>' (version format not fixed)",
                  any(f"rollback commanded: slot {frm}" in x and f"to slot {to}" in x for x in texts), f"{texts[-3:]}")
        advance(ctx, 11)
        ctx.eq("the started image confirms itself", u.identify().get(10), b"\x00")
    if not failed_trial_after_rollback(ctx, s):
        return
    aborted_staging_part(ctx, s)


@test("T-EMU-IDLE")
def t_emu_idle(ctx: Ctx):
    """Information for the emulator's idle analysis, not judged: GET_STATS before and after 60 s
    of radio time with no session and no traffic (the bench sends nothing during time.advance)."""
    need_clock(ctx)
    from .mgmt import stats

    def emu_t():
        return (ctx.fixture("hw.observe") or {}).get("t_us") if "hw.observe" in ctx.endpoint.get("fixtures", []) else None

    def dump(st):
        return ", ".join(f"{k}={st[k]}" for k in sorted(st)) if st else "no GET_STATS answer"

    with Mgmt(ctx.net) as c:
        before = stats(c)
    t0, w0 = emu_t(), time.monotonic()
    ctx.fixture("time.advance", _timeout=ADVANCE_WALL(60), us=60_000_000)
    w1, t1 = time.monotonic(), emu_t()
    with Mgmt(ctx.net) as c:
        after = stats(c)
    ctx.check("information (not judged): GET_STATS before the 60 s", True, dump(before))
    ctx.check("information (not judged): GET_STATS after the 60 s", True, dump(after))
    ctx.check("information (not judged): emulated t_us before and after, wall time of the advance", True,
              f"t_us {t0} -> {t1} ({(t1 - t0) / 1e6:.3f} s emulated), wall {w1 - w0:.3f} s"
              if t0 is not None and t1 is not None else f"no hw.observe t_us; wall {w1 - w0:.3f} s")


# ---------------- 0067: the image check, VERIFY, tag 9 and the boot-stage refusals ----------------
def reheader(h: bytes, img: bytes, version=None, slot=None) -> bytes:
    """A real package header with its length and SHA-256 set for img, and optionally another
    version (bytes 10-13) or slot (byte 52); every other byte kept as the firmware side built it."""
    b = bytearray(h)
    b[14:18] = struct.pack(">I", len(img))
    b[18:50] = hashlib.sha256(img).digest()
    if version is not None:
        b[10:14] = bytes([version[0], version[1]]) + struct.pack(">H", version[2])
    if slot is not None:
        b[52] = slot
    return bytes(b)


def flip(img: bytes, at: int | None = None) -> bytes:
    """One byte of the image changed (the middle one by default)."""
    b = bytearray(img)
    b[len(b) // 2 if at is None else at] ^= 0x5A
    return bytes(b)


def tag9(t: dict, which: int = 1) -> bytes:
    """IDENTIFY tag 9: byte 0 the running image, byte 1 the other slot."""
    return t.get(9, b"..")[which:which + 1]


def stage(u: Updater, img: bytes, hdr: bytes):
    """BEGIN and every block; the status of the first refusal, else 0."""
    r = u.begin(hdr)
    if not r or r["status"] != 0:
        return r["status"] if r else None
    st, _ = u.blocks(img, struct.unpack(">H", r["payload"][:2])[0])
    return st


@test("T-A1-88")
def t_a1_88(ctx: Ctx):
    """A1.8 "Image check", "UPDATE_VERIFY" (0067): packages whose SHA-256 matches the header but
    whose image is not runnable get 55 at VERIFY and at ACTIVATE; nothing changes; tag 9 = 0;
    sending the right blocks again and verifying again succeeds."""
    from .update import model_image
    s = secret(ctx)
    with updating(ctx, s) as u:
        run, other, ver, lay = facts(ctx, u)
    nv = newer(ver)
    # (case, image, header or None, the check words the log may name: A1.8 "Log names")
    cases = [("no image record", image(SMALL, seed=881), None, {"no-record"})]
    if is_model(ctx.endpoint):
        # the model's own record (0067 leaves the layout to the firmware)
        mi = lambda **kw: model_image(SMALL, other, nv, seed=882, **kw)
        base_run = 0x08000000 + {1: 2, 2: 4}[run] * 128 * 1024
        cases += [("a record for other hardware", mi(hw=HW_ID + 1), None, {"hardware"}),
                  ("a record of the boot stage", mi(kind=2), None, {"kind"}),
                  ("linked for the running slot", mi(rslot=run), pkg(mi(rslot=run), nv, 0), {"slot"}),
                  ("a failing integrity check", flip(mi()), None, {"integrity"}),
                  ("an entry point outside the slot", mi(entry=base_run + 0x201), None, {"vectors"}),
                  ("the record's version differs from the header", mi(), pkg(mi(), newer(nv), other), {"header"}),
                  ("the record's length differs from the header", mi(rlen=SMALL - 4), None, {"header"})]
    else:
        real, run_real = real_package(ctx, other), real_package(ctx, run)
        if real:
            h, img, f = real
            # 32 bytes appended: hash and image check pass (judged over the record's length), the
            # record against the header fails: "header" (A1.8 "Image check"; 0067 point 1)
            cases += [("a failing integrity check", flip(img), reheader(h, flip(img), slot=other), {"integrity"}),
                      ("the record's version differs from the header", img, reheader(h, img, version=newer(f["version"]), slot=other),
                       {"header"}),
                      ("the record's length differs from the header", img + b"\xff" * 32, reheader(h, img + b"\xff" * 32, slot=other),
                       {"header"})]
        if run_real:
            h, img, f = run_real
            cases.append(("linked for the running slot", img, reheader(h, img, slot=0), {"slot"}))
        # the record's layout is the firmware's, so these are built on the firmware side (opaque
        # bytes, one per slot; hash and header right, so only the image check refuses them)
        for key, name, word in (("hw", "a record for other hardware", "hardware"), ("kind", "a record of the boot stage", "kind"),
                                ("entry", "an entry point outside the slot", "vectors")):
            bad = real_package(ctx, other, f"package_bad_{key}")
            if bad:
                cases.append((name, bad[1], bad[0], {word}))
            else:
                ctx.notes.append(f"{name}: not run, needs params.package_bad_{key}_{'ab'[other - 1]}")
        if not (real and run_real):
            ctx.notes.append("the cases built from real packages need params.package_slot_a and _b")
    import re
    for name, img, hdr, words in cases:
        with updating(ctx, s) as u:
            t0 = u.identify()
            st = stage(u, img, hdr or pkg(img, nv, other))
            if not ctx.eq(f"{name}: UPDATE_BEGIN and every block accepted", st, 0):
                continue
            n0 = last_log_seq(u)
            r = u.req("UPDATE_VERIFY")
            ctx.eq(f"{name}: UPDATE_VERIFY 55", r["status"] if r else None, 55)
            texts = logs_since(u, n0)
            ctx.check(f"{name}: the failed check named in the log ({' or '.join(sorted(words))})",
                      any(re.search(rf"\b{re.escape(w)}\b", x) for x in texts for w in words), f"{texts[-3:]}")
            r = u.req("UPDATE_ACTIVATE", b"\x00")
            ctx.eq(f"{name}: UPDATE_ACTIVATE 55", r["status"] if r else None, 55)
            t = u.identify()
            ctx.eq(f"{name}: running image and boot record unchanged (tags 23, 10)", (t.get(23), t.get(10)), (t0.get(23), t0.get(10)))
            ctx.eq(f"{name}: tag 9 for the staging slot 0", tag9(t), b"\x00")
    # the transfer stays open after a failed verify: the right blocks again, then a good verify
    with updating(ctx, s) as u:
        gimg, ghdr, _ = good_package(ctx, other, ver, 889)
        st = stage(u, flip(gimg), ghdr)
        if ctx.eq("wrong blocks for a good header: accepted", st, 0):
            r = u.req("UPDATE_VERIFY")
            ctx.eq("UPDATE_VERIFY 55 (the hash)", r["status"] if r else None, 55)
            r = u.req("UPDATE_ACTIVATE", b"\x00")
            ctx.eq("UPDATE_ACTIVATE 55 until a verify succeeds", r["status"] if r else None, 55)
            bs = 512
            st, _ = u.blocks(gimg, bs)
            ctx.eq("the right blocks sent again: accepted", st, 0)
            r = u.req("UPDATE_VERIFY")
            ctx.eq("UPDATE_VERIFY again: 0", r["status"] if r else None, 0)
            ctx.eq("tag 9 for the staging slot 1 after the good verify", tag9(u.identify()), b"\x01")
            st, _ = u.blocks(gimg[:bs], bs)
            ctx.eq("block 0 sent again alone (a new request id): accepted", st, 0)
            r = u.req("UPDATE_ACTIVATE", b"\x00")
            ctx.eq("a block after the good verify cancels it: UPDATE_ACTIVATE 55", r["status"] if r else None, 55)
            stt = u.status() or {}
            rec, cnt = stt.get("received"), stt.get("count")
            ctx.check("UPDATE_STATUS: blocks received at most the count", rec is not None and cnt and rec <= cnt, f"{stt}")
            r = u.req("UPDATE_VERIFY")
            if rec is not None and cnt and rec < cnt:
                ctx.notes.append(f"the radio counts {cnt - rec} blocks as not received again after one block was sent again")
                ctx.eq("with blocks counted as not received again: UPDATE_VERIFY 55", r["status"] if r else None, 55)
                st, _ = u.blocks(gimg, bs)
                r = u.req("UPDATE_VERIFY")
            ctx.eq("the last data per block verifies: UPDATE_VERIFY 0", r["status"] if r else None, 0)
    missing_block(ctx, s, 884)
    store_full(ctx, s, 885)


def named(texts: list[str], word: str) -> bool:
    import re
    return any(re.search(rf"(?<![\w-]){re.escape(word)}(?![\w-])", x) for x in texts)


def missing_block(ctx, s: bytes, seed: int):
    """T-A1-88 (0067 addendum): the last block not sent: 55 with missing-blocks in the log, not hash;
    sending it lets the verify succeed."""
    from .update import block_payload
    with updating(ctx, s) as u:
        run, other, ver, lay = facts(ctx, u)
        img, hdr, _ = good_package(ctx, other, ver, seed)
        r = u.begin(hdr)
        if not ctx.eq("missing block: UPDATE_BEGIN accepted", r["status"] if r else None, 0):
            return
        n = (len(img) + 511) // 512
        st, _ = u.blocks(img[:512 * (n - 1)])
        if not ctx.eq("missing block: every block but the last accepted", st, 0):
            return
        n0 = last_log_seq(u)
        r = u.req("UPDATE_VERIFY")
        ctx.eq("missing block: UPDATE_VERIFY 55", r["status"] if r else None, 55)
        texts = logs_since(u, n0)
        ctx.check("missing block: the log names missing-blocks, not hash", named(texts, "missing-blocks") and not named(texts, "hash"),
                  f"{texts[-3:]}")
        ctx.eq("missing block: the transfer stays open (UPDATE_STATUS receiving, blocks received)",
               [(u.status() or {}).get(k) for k in ("state", "received")], [1, n - 1])
        r = u.req("UPDATE_BLOCK", block_payload(n - 1, img[512 * (n - 1):]))
        ctx.eq("missing block: the last block sent: accepted", r["status"] if r else None, 0)
        r = u.req("UPDATE_VERIFY")
        ctx.eq("missing block: UPDATE_VERIFY 0", r["status"] if r else None, 0)


def judge_64(ctx, u: Updater, k: int, payload: bytes, n0: int, before: dict | None, received_before: bool = False):
    """What follows a 64 on block k: the log line, the transfer and its count unchanged, and a new
    request with the same block taken. `received_before`: block k was received already (the emulator's loop sends block 1
    again), so taking it adds none: "blocks received" stays as it was, all of the transfer's blocks."""
    ctx.check("store full: the log shows 'store: room made (update)'", any("store: room made (update)" in x for x in logs_since(u, n0)),
              f"{logs_since(u, n0)[-3:]}")
    st = u.status() or {}
    ctx.eq("store full: the transfer still receiving, the same blocks received", (st.get("state"), st.get("received")),
           ((before or {}).get("state"), (before or {}).get("received")))
    r = u.req("UPDATE_BLOCK", payload)
    ctx.eq(f"store full: block {k} sent again with a new request id: taken", r["status"] if r else None, 0)
    after = u.status() or {}
    if received_before:
        ctx.eq(f"store full: block {k} was received already: blocks received unchanged, all of the transfer's",
               (after.get("received"), after.get("count")), ((before or {}).get("received"), (before or {}).get("count")))
        ctx.check("store full: every block of the transfer received", after.get("count") is not None
                  and after.get("received") == after.get("count"), f"UPDATE_STATUS {after}")
    else:
        ctx.eq("store full: one block more received", after.get("received"), (before or {}).get("received", -9) + 1)


FULL_WORD = bytes(32)  # the words that fill the store's free tail: programmed (not 0xFF), no record (magic 0)


def free_tail(data: bytes, word: int = 32) -> int | None:
    """The offset of the first flash word from which the sector is erased (0xFF) to its end; None if the last word
    is programmed (no room at all)."""
    end = len(data)
    k = end
    while k >= word and data[k - word:k] == b"\xff" * word:
        k -= word
    return None if k == end else k


def store_full_way(ctx) -> str | None:
    """T-A1-88's "store made full": the reference model's store.full; on an emulator the free tail of the live store
    sector filled (store.map for the live generation, flash.dump, flash.fill); None: neither."""
    fx = set(ctx.endpoint.get("fixtures", []))
    if "store.full" in fx:
        return "store.full"
    return "store.map" if {"store.map", "flash.dump", "flash.fill"} <= fx else None


def make_store_full(ctx, label: str, room: int = 0) -> tuple[int, int] | None | bool:
    """The next store write finds no room. store.full on the model (True); on an emulator the live store sector's free
    tail, from its first erased flash word to its end, filled with programmed words that hold no record (flash.fill):
    (address, length) of the fill, for put_back_fill; None (a failed check or a part) where it could not be made. Whether
    the firmware sees no room depends on its finding its free space from flash, not from a pointer kept in RAM (the
    firmware's choice): the result notes it."""
    way = store_full_way(ctx)
    if way == "store.full":
        ctx.fixture("store.full")
        return True
    if way is None:
        ctx.part(f"{label}: not run, needs store.full or store.map with flash.dump and flash.fill")
        return None
    from .storemap import from_fixture
    from .t_flash import live_sector, sectors_seen
    from .t_stale import dump, fill
    smap = from_fixture(ctx)
    if smap is None:
        return None
    g = live_sector(ctx, smap)
    if not ctx.check(f"{label}: the live store sector found by the store map (0104)", g is not None,
                     "no begin record with a programmed commit word, and no single first generation (begin version 2): "
                     + (sectors_seen(ctx, smap) if g is None else "")):
        return None
    sec = g["sector"]
    # the room the store writes into ends kept_at_end bytes before the sector's end ([room]; fw, 7 Dec 2026): that tail
    # is left alone (the factory-reset mark and the C-3 state records go there)
    hi = dict(smap.sectors)[sec] - smap.kept_at_end - room  # `room` bytes stay erased below the kept tail (free() after a start)
    k = free_tail(dump(ctx, sec)[:hi - sec], smap.flash_word)
    if k is None:
        ctx.notes.append(f"{label}: the live store sector {sec:#x} has no free word left already")
        return (sec, 0)
    if hi - sec - k <= 0:
        ctx.notes.append(f"{label}: the live store sector {sec:#x} has {hi + room - sec - k} bytes free already, not more than the {room} left")
        return (sec, 0)
    fill(ctx, sec, FULL_WORD, at=k, length=hi - sec - k)
    note = (f"{label}: the free tail of the live store sector made full by flash.fill ({sec + k:#x} to {hi:#x}, "
            f"programmed words with no record, {room} bytes left free before the kept tail); that the firmware then sees no "
            "room assumes it finds its free space from flash")
    if note not in ctx.notes:
        ctx.notes.append(note)
    return (sec + k, hi - sec - k)


def put_back_fill(ctx, fill_at) -> None:
    """After the case: a fill still in place (no compaction erased its sector) erased again by flash.fill."""
    if not isinstance(fill_at, tuple) or not fill_at[1]:
        return
    from .t_stale import fill
    a, n = fill_at
    head = bytes.fromhex((ctx.fixture("flash.dump", address=a, len=32) or {}).get("hex", ""))
    if head == FULL_WORD:
        fill(ctx, a, None, length=n)
        ctx.notes.append(f"the store-full fill at {a:#x} was still in place after the case: erased again")


def store_full(ctx, s: bytes, seed: int):
    """T-A1-88 (0067 addendum, full store): an UPDATE_BLOCK gets 64; a verify with the store full
    succeeds."""
    from .update import block_payload
    if store_full_way(ctx) is None:
        ctx.notes.append("store full not run: no store.full, nor store.map with flash.dump and flash.fill (the next update "
                         "request finds no room in the store); a 64 in any other transfer is followed as the host rule says")
        return
    fills: list = []
    try:
        store_full_case(ctx, s, seed, fills)
    finally:
        for f in fills:
            put_back_fill(ctx, f)


def store_full_case(ctx, s: bytes, seed: int, fills: list):
    if store_full_way(ctx) == "store.full":
        return store_full_case_model(ctx, s, seed, fills)
    return store_full_case_flash(ctx, s, seed, fills)


# The emulator's route to the block's 64 (fw, 7 Dec 2026): UPDATE_BEGIN makes sure 4096 bytes are free for the staging marks
# (it compacts when fewer are), each good verify clears the mark (32 bytes) and a block sent after it sets it again (32), and a
# block with the mark not set needs 64 free (32 for the mark, 32 kept for the clear). So the store is first filled to leave a
# little more than the reservation, the boot counter's 32 written at the restart included, and the transfer then cycles
# verify and block 1 until a block finds less than 64 and gets 64. Block 1, not block 0: the first block of a slot sector sent
# again erases that sector and counts its other 255 blocks as not received (A1.8 'Blocks sent again'; fw, 8 Dec), so the next
# verify gets 55 missing-blocks; block 1 with the same bytes is taken with no slot write and still sets the mark.
BEGIN_RESERVE = 4096
LOOP_ROOM = BEGIN_RESERVE + 32 + 64  # after the restart's boot counter (32): 4160 free at the begin, one cycle above 4096
MAX_CYCLES = 80  # 4160 / 64 is 65 cycles to a block that finds less than 64
ROOM_MADE = "store: room made (update)"


def store_full_case_flash(ctx, s: bytes, seed: int, fills: list):
    """The emulator: the live store sector's tail filled so that LOOP_ROOM bytes stay free, a RESTART (the image reads its
    free space from flash only when it opens the store), then one transfer: every block, a good UPDATE_VERIFY, block 1 sent
    again, a verify again, ..., until a block gets 64, at most MAX_CYCLES cycles. A begin that compacts (the fill left less
    than the reservation) gives a whole fresh sector, which no number of cycles uses up: then the case is a part."""
    from .update import block_payload
    with updating(ctx, s) as u:  # its end RESTARTs the radio, which reads the store again
        run, other, ver, lay = facts(ctx, u)
        img, hdr, _ = good_package(ctx, other, ver, seed)
        f = make_store_full(ctx, "store full", room=LOOP_ROOM)
        if f is None:
            return
        fills.append(f)
    with updating(ctx, s) as u:
        n_begin = last_log_seq(u)
        r = u.begin(hdr)
        if not ctx.eq("store full: UPDATE_BEGIN accepted", r["status"] if r else None, 0):
            return
        if any("store: compaction" in x for x in logs_since(u, n_begin)):
            ctx.part("store full: the begin compacted (the fill left less than its 4096-byte reservation), so the transfer has "
                     "a fresh sector that the cycles cannot fill: not judged. A part is not a pass")
            ctx.no_pass = True
            return
        st, _ = u.blocks(img)
        if not ctx.eq("store full: every block accepted", st, 0):
            return
        payload = block_payload(1, img[512:1024])
        for k in range(1, MAX_CYCLES + 1):
            nv = last_log_seq(u)
            r = u.req("UPDATE_VERIFY")
            if not ctx.check(f"store full: cycle {k}: UPDATE_VERIFY 0", r is not None and r["status"] == 0,
                             f"status {r['status'] if r else None}; UPDATE_STATUS {u.status()}; log since the verify "
                             f"{logs_since(u, nv)[-3:]}"):
                return
            before, n0 = u.status(), last_log_seq(u)
            data = u.post("UPDATE_BLOCK", payload)
            r = u.collect(data, f"UPDATE_BLOCK 1, cycle {k}") if data else None
            got = r["status"] if r else None
            if got == 64:
                ctx.notes.append(f"store full: the block of cycle {k} got 64")
                r = u.collect(data, "UPDATE_BLOCK 1 repeated")
                ctx.eq("store full: a repeat with the same id gets 64 again", r["status"] if r else None, 64)
                judge_64(ctx, u, 1, payload, n0, before, received_before=True)
                break
            if not ctx.eq(f"store full: cycle {k}: block 1 sent again after the good verify: 0 (or 64 once the room is short)",
                          got, 0):
                return
        else:
            ctx.check(f"store full: a block gets 64 within {MAX_CYCLES} cycles of a good verify and block 1 again", False,
                      f"{MAX_CYCLES} cycles, each block 1 sent again answered 0; log {logs_since(u, n_begin)[-4:]}")
            return
    ctx.part("store full at the verify: not reached on the emulator. A block keeps 32 bytes for the verify's clear, so in "
             "this loop a block finds the store full before a verify can; a part is not a pass")


def store_full_case_model(ctx, s: bytes, seed: int, fills: list):
    from .update import block_payload
    with updating(ctx, s) as u:
        run, other, ver, lay = facts(ctx, u)
        img, hdr, _ = good_package(ctx, other, ver, seed)
        r = u.begin(hdr)
        if not ctx.eq("store full: UPDATE_BEGIN accepted", r["status"] if r else None, 0):
            return
        n = (len(img) + 511) // 512
        st, _ = u.blocks(img[:1024])
        before, n0 = u.status(), last_log_seq(u)
        f = make_store_full(ctx, "store full")
        if f is None:
            return
        fills.append(f)
        payload = block_payload(2, img[1024:1536])
        data = u.post("UPDATE_BLOCK", payload)
        r = u.collect(data, "UPDATE_BLOCK 2") if data else None
        if not ctx.eq("store full: UPDATE_BLOCK 64", r["status"] if r else None, 64):
            return
        r = u.collect(data, "UPDATE_BLOCK 2 repeated")
        ctx.eq("store full: a repeat with the same id gets 64 again", r["status"] if r else None, 64)
        judge_64(ctx, u, 2, payload, n0, before)
        st, _ = u.blocks(img, start=3)
        ctx.eq("store full: the rest of the blocks", st, 0)
        f = make_store_full(ctx, "store full at the verify")
        if f is None:
            return
        fills.append(f)
        n0 = last_log_seq(u)
        r = u.req("UPDATE_VERIFY")
        ctx.eq("store full: UPDATE_VERIFY succeeds", r["status"] if r else None, 0)
        ctx.check("store full: the verify made room ('store: room made (update)' logged)",
                  any("store: room made (update)" in x for x in logs_since(u, n0)), f"{logs_since(u, n0)[-3:]}")


def corrupt(ctx, slot: int, release: bool = False, length: int | None = None):
    """slot.corrupt (v1.8): one bit of the byte at the middle of the image in that slot changed
    (offset from the slot start; ECC kept consistent, so it reads as changed data); release writes
    it back. The image length: given, else from the runner's package for that slot (the image the
    slot holds), else on the reference model any (it ignores the offset)."""
    if "slot.corrupt" not in ctx.endpoint.get("fixtures", []):
        raise PartSkip("needs slot.corrupt (one byte of a slot changed)")
    done = ctx.__dict__.setdefault("_corrupted", set())
    if release:
        if slot in done:
            ctx.fixture("slot.corrupt", slot=slot, restore=True)
            done.discard(slot)
        return
    if length is None:
        real = real_package(ctx, slot)
        if real:
            length = real[2]["length"]
        elif is_model(ctx.endpoint):
            length = 2
        else:
            raise PartSkip(f"the image length in slot {'AB'[slot - 1]} is unknown: needs params.package_slot_{'ab'[slot - 1]}")
    r = ctx.fixture("slot.corrupt", slot=slot, offset=length // 2) or {}
    done.add(slot)
    if "old" in r and "new" in r:
        ctx.check(f"slot.corrupt: the byte at {r.get('address')} changed", r["old"] != r["new"], f"old {r['old']}, new {r['new']}")


@test("T-A1-89", whole=("slot.corrupt", "ch394.silent", "package_slot_a", "package_slot_b"))
def t_a1_89(ctx: Ctx):
    """A1.8 "Integrity in IDENTIFY" (0067): tag 9 for the other slot."""
    need_clock(ctx)
    s = secret(ctx)
    with updating(ctx, s) as u:
        run, other, ver, lay = facts(ctx, u)
        r = u.begin(pkg(image(SMALL, seed=891), newer(ver), other))
        if ctx.eq("UPDATE_BEGIN accepted", r["status"] if r else None, 0):
            ctx.eq("from the first erase of UPDATE_BEGIN: 0", tag9(u.identify()), b"\x00")
            u.req("UPDATE_ABORT")
            ctx.eq("after UPDATE_ABORT: 0", tag9(u.identify()), b"\x00")
    with updating(ctx, s) as u:
        ctx.eq("after a restart: still 0", tag9(u.identify()), b"\x00")
        r = u.req("ROLLBACK")
        ctx.eq("ROLLBACK with the other slot at 0: 55, nothing changes", (r["status"] if r else None, u.identify().get(23, b"")[:1]),
               (55, bytes([run])))
        img = image(SMALL, seed=892)
        if stage(u, img, pkg(img, newer(ver), other)) == 0:
            r = u.req("UPDATE_VERIFY")
            ctx.eq("a synthetic image: VERIFY 55", r["status"] if r else None, 55)
            ctx.eq("after a failed verify: 0", tag9(u.identify()), b"\x00")
    with updating(ctx, s) as u:
        ctx.eq("after a failed verify and a restart: 0", tag9(u.identify()), b"\x00")
        gimg, ghdr, _ = good_package(ctx, other, ver, 893)
        ctx.eq("a good package verifies", u.full(gimg, ghdr), (0, "verified"))
        ctx.eq("after a good verify: 1", tag9(u.identify()), b"\x01")
    # 2: a confirmed other image with one byte changed, judged at the next start
    a = activate_new(ctx, s, 894)
    if not ctx.check("an update installed", a is not None, ctx.__dict__.get("_upd_fail") or "the update did not complete"):
        return
    with updating(ctx, s, restart_at_end=False) as u:
        advance(ctx, 11)
        ctx.eq("confirmed; the other slot (the previous image) 1", (u.identify().get(10), tag9(u.identify())), (b"\x00", b"\x01"))
    corrupt(ctx, a[0])
    try:
        with updating(ctx, s) as u:
            pass
        with updating(ctx, s) as u:
            t = u.identify()
            ctx.eq("one byte of the confirmed other image changed, after a restart: 2", tag9(t), b"\x02")
            r = u.req("ROLLBACK")
            ctx.eq("ROLLBACK with the other slot at 2: 55, nothing changes", (r["status"] if r else None, u.identify().get(23, b"")[:1]),
                   (55, bytes([a[1]])))
    finally:
        corrupt(ctx, a[0], release=True)
    # a trial that failed to confirm itself: its slot keeps 1, and ROLLBACK to it starts it as a
    # trial again (0067; 0064 item 3.1)
    if not ({"trial.sim", "ch394.silent"} & set(ctx.endpoint.get("fixtures", []))):
        raise PartSkip("failed-trial part: needs trial.sim or ch394.silent (a trial that cannot confirm itself)")
    b = activate_new(ctx, s, 895, net_down=True)
    if not ctx.check("an update installed for a trial that fails", b is not None, ctx.__dict__.get("_upd_fail") or "the update did not complete"):
        return
    trial_rolls_back(ctx)
    with updating(ctx, s, restart_at_end=False) as u:
        t = u.identify()
        ctx.eq("the failed trial rolled back (tag 23 the previous slot, tag 10 = 2)", (t.get(23, b"")[:1], t.get(10)),
               (bytes([b[0]]), b"\x02"))
        ctx.eq("the failed trial's slot keeps tag 9 = 1", tag9(t), b"\x01")
        r = u.req("ROLLBACK")
        ctx.eq("ROLLBACK to it: accepted", r["status"] if r else None, 0)
    time.sleep(0.3)
    wait_reachable(ctx, "ROLLBACK to the failed trial's slot")
    with updating(ctx, s, restart_at_end=False) as u:
        t = u.identify()
        ctx.eq("it starts as a trial (tag 23 its slot, tag 10 = 1)", (t.get(23, b"")[:1], t.get(10)), (bytes([b[1]]), b"\x01"))
        advance(ctx, 11)
        ctx.eq("with the network up it confirms itself", u.identify().get(10), b"\x00")


@test("T-A1-90", whole=("slot.corrupt", "package_slot_a", "package_slot_b"))
def t_a1_90(ctx: Ctx):
    """A1.8 "Boot-stage refusals" (0067)."""
    need_clock(ctx)
    ctx.need("slot.corrupt")  # every case changes a slot: without it nothing of the claim is shown
    s = secret(ctx)
    # 1: the staged image changed after a good verify and UPDATE_ACTIVATE
    with updating(ctx, s, restart_at_end=False) as u:
        run, other, ver, lay = facts(ctx, u)
        gimg, ghdr, _ = good_package(ctx, other, ver, 901)
        if not ctx.eq("a good package verifies", u.full(gimg, ghdr), (0, "verified")):
            return
        n0 = last_log_seq(u)
        corrupt(ctx, other, length=len(gimg))
        r = u.req("UPDATE_ACTIVATE", b"\x00")
        ctx.eq("UPDATE_ACTIVATE 0 (it adds no check)", r["status"] if r else None, 0)
    try:
        time.sleep(0.3)
        wait_reachable(ctx, "UPDATE_ACTIVATE")
        with updating(ctx, s) as u:
            t = u.identify()
            ctx.eq("the trial slot refused: the previous image starts, tag 10 = 2", (t.get(23, b"")[:1], t.get(10)), (bytes([run]), b"\x02"))
            texts = logs_since(u, n0)
            want = f"boot: slot {'AB'[other - 1]} refused: integrity"
            ctx.check(f"logged: '{want}'", any(want in x for x in texts), f"{texts[-3:]}")
    finally:
        corrupt(ctx, other, release=True)
    # 2: the confirmed active image changed, the other slot good: the other starts without a trial
    a = activate_new(ctx, s, 902)
    if not ctx.check("an update installed", a is not None, ctx.__dict__.get("_upd_fail") or "the update did not complete"):
        return
    with updating(ctx, s, restart_at_end=False) as u:
        advance(ctx, 11)
        ctx.eq("confirmed", u.identify().get(10), b"\x00")
        n0 = last_log_seq(u)
    # the running slot changed: it runs in place from flash, so the change acts on the running code at once.
    # A1.8 "Boot-stage refusals" judges a start, so the radio is started afresh by a power cycle right after
    # the change (on the reference model, which runs no code from the slot, by a RESTART)
    corrupt(ctx, a[1])
    try:
        cycled = "power.cycle" in ctx.endpoint.get("fixtures", []) and not is_model(ctx.endpoint)
        if cycled:
            ctx.fixture("power.cycle")
            wait_reachable(ctx, "a power cycle after the active slot changed")
        else:
            with updating(ctx, s) as u:
                pass
        with updating(ctx, s, restart_at_end=False) as u:
            t = u.identify()
            ctx.eq("the active slot refused: the other slot starts without a trial (tag 23, tag 10 = 2)",
                   (t.get(23, b"")[:1], t.get(10)), (bytes([a[0]]), b"\x02"))
            texts = run_log(u, n0, cycled)
            want = [f"boot: slot {'AB'[a[1] - 1]} refused: integrity",
                    f"boot: fallback to slot {'AB'[a[0] - 1]} (active slot refused, no trial)"]
            ctx.check(f"logged one after the other: {want}", any(texts[i:i + 2] == want for i in range(len(texts))), f"{texts[-5:]}")
    finally:
        corrupt(ctx, a[1], release=True)
    # 3: both slots changed: safe state, no answer (an emulator; the model does not model it)
    if is_model(ctx.endpoint):
        ctx.part("both slots changed: not run on the reference model (the safe state without network is not modelled)")
        return
    ctx.need("power.cycle")
    try:
        corrupt(ctx, 1)
        corrupt(ctx, 2)
        ctx.fixture("power.cycle")
        radio_wait(ctx, 3.0)  # radio time: on a slow emulator the start is given as long as on the radio
        with Host(ctx.net) as h:
            # a discovery about every second, for 5 s of radio time (scaled by the emulated-to-wall ratio)
            judge_silent(ctx, "both slots changed: the radio does not answer (discovery, 5 s of radio time)", 5.0,
                         lambda: h.discover(0.25), every=0.75)
    finally:
        corrupt(ctx, 1, release=True)
        corrupt(ctx, 2, release=True)
        ctx.fixture("power.cycle")
        wait_reachable(ctx, "after both slots were restored")
