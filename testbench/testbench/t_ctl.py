"""T-A1-93: g7250ctl (ctl's management tool, A1.1a) against the reference model. The bench runs it through the
endpoint's params.g7250ctl (a command template, below) and judges its traffic from the model's net.log, with the
management datagrams whole (net.log `data` for port 7251), and the dropped replies from the model's net.drop. What
ctl must provide is in the docstring of t_a1_93.

MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST.
"""
from __future__ import annotations

import json
import shlex
import struct
import subprocess

from .core import Ctx, Skip, test
from .mgmt import CMD, FLASH_CMDS, MAGIC

NAME = {v: k for k, v in CMD.items()}
RESET_CMDS = {"RESTART", "UPDATE_ACTIVATE"}


def requests_of(entries: list[dict], port: int | None = None) -> list[dict]:
    """The management requests in net.log (to_radio, radio port 7251, `data` whole), in order: t_us, source port,
    id, command name, authenticated (flags bit 0), payload."""
    out = []
    for e in entries:
        if e.get("dir") != "to_radio" or e.get("radio_port") != 7251 or not e.get("data"):
            continue
        d = bytes.fromhex(e["data"])
        if len(d) < 18 or struct.unpack_from(">I", d)[0] != MAGIC:
            continue
        _, _, _, typ, flags, rid, cmd, _, n = struct.unpack_from(">IBBBBIHHH", d)
        src = int(str(e.get("peer", "")).rsplit(":", 1)[-1] or 0)
        if port is not None and src != port:
            continue
        out.append(dict(t_us=e["t_us"], port=src, id=rid, cmd=NAME.get(cmd, cmd), auth=bool(flags & 1),
                        payload=d[18:18 + n]))
    return out


def judge_ids(reqs: list[dict]) -> list[str]:
    """A1.4: a retransmission repeats id, command and payload; every new request gets a new id. The faults found."""
    seen: dict[int, tuple] = {}
    bad = []
    for r in reqs:
        key = (r["cmd"], r["payload"])
        if r["id"] in seen and seen[r["id"]] != key:
            bad.append(f"id {r['id']} reused for {r['cmd']} after {seen[r['id']][0]}")
        seen.setdefault(r["id"], key)
    return bad


def judge_retransmits(reqs: list[dict], dropped_ids: set[int]) -> list[str]:
    """A1.4: for a request whose reply never came, sends every 500 ms (0.4 to 0.6 s apart), 5 retransmissions; for one
    that may do flash work, for at least 16 s. The faults found."""
    bad = []
    for rid in dropped_ids:
        ts = [r["t_us"] / 1e6 for r in reqs if r["id"] == rid]
        if not ts:
            bad.append(f"id {rid}: not sent")
            continue
        cmd = next(r["cmd"] for r in reqs if r["id"] == rid)
        gaps = [b - a for a, b in zip(ts, ts[1:])]
        if any(not 0.4 <= g <= 0.6 for g in gaps):
            bad.append(f"id {rid} ({cmd}): gaps {[round(g, 2) for g in gaps]} s, not 500 ms")
        if cmd in FLASH_CMDS:
            if ts[-1] - ts[0] < 15.9:
                bad.append(f"id {rid} ({cmd}): retransmitted for {ts[-1] - ts[0]:.1f} s, not 16 s (flash work)")
        elif len(ts) != 6:
            bad.append(f"id {rid} ({cmd}): {len(ts) - 1} retransmissions, not 5")
    return bad


def judge_challenges(reqs: list[dict]) -> list[str]:
    """A1.10: each authenticated request (a new id) uses one fresh challenge: a GET_CHALLENGE between it and the
    previous authenticated request. The faults found."""
    bad, fresh, done = [], False, set()
    for r in reqs:
        if r["cmd"] == "GET_CHALLENGE":
            fresh = True
        elif r["auth"] and r["id"] not in done:
            if not fresh:
                bad.append(f"{r['cmd']} id {r['id']}: no fresh GET_CHALLENGE before it")
            fresh = False
            done.add(r["id"])
    return bad


def replies_of(entries: list[dict], port: int) -> list[dict]:
    """The management replies to host port `port` in net.log (from_radio, radio port 7251, `data` whole): id, command,
    status."""
    out = []
    for e in entries:
        if e.get("dir") != "from_radio" or e.get("radio_port") != 7251 or not e.get("data"):
            continue
        if not str(e.get("peer", "")).endswith(f":{port}"):
            continue
        d = bytes.fromhex(e["data"])
        if len(d) < 18 or struct.unpack_from(">I", d)[0] != MAGIC:
            continue
        _, _, _, _, _, rid, cmd, status, _ = struct.unpack_from(">IBBBBIHHH", d)
        out.append(dict(t_us=e["t_us"], id=rid, cmd=NAME.get(cmd, cmd), status=status))
    return out


def package_file(hdr: bytes, img: bytes, fault: str | None = None) -> bytes:
    """A package file (Annex M "Package file": the 53-byte header, then the image), or one with a fault ctl must
    refuse before UPDATE_BEGIN: length, magic, header_version, signature_length, hash."""
    h, im = bytearray(hdr), bytearray(img)
    if fault == "magic":
        h[0:4] = b"XXXX"
    elif fault == "header_version":
        h[4] = 2
    elif fault == "signature_length":
        h[50:52] = (1).to_bytes(2, "big")
    elif fault == "hash":
        im[0] ^= 0xFF
    data = bytes(h) + bytes(im)
    return data + b"\x00" if fault == "length" else data


BAD_FILES = ("length", "magic", "header_version", "signature_length", "hash")


def ctl_port(ctx) -> int:
    """The local port ctl binds (its --local-port): near the top of the bench host's range, apart from the bench's
    own sockets, so its requests are told apart in net.log."""
    lo, hi = (ctx.endpoint.get("hosts") or [{}])[0].get("ports", [0, 0])
    return hi - 3 if hi else 0


def ctl_sum_ok(template: str) -> tuple[bool, str]:
    """The binary of the g7250ctl template (its first word) against the SHA-256 in `<binary>.sha256` beside it (ctl's
    build: the path given in params.g7250ctl, built by ctl in its own rgate job; openg7250, 8 Dec)."""
    import hashlib
    import os
    binary = shlex.split(template)[0]
    sumfile = binary + ".sha256"
    if not os.path.exists(binary) or not os.path.exists(sumfile):
        return False, f"{binary} or {sumfile} missing"
    want = open(sumfile).read().split()[0].lower() if open(sumfile).read().split() else ""
    got = hashlib.sha256(open(binary, "rb").read()).hexdigest()
    return got == want, f"sha256 {got[:16]}, the file says {want[:16]}"


def run_ctl(ctx, args: str, timeout: float = 120) -> dict:
    """params.g7250ctl formatted with {ip}, {port} (the model's management port), {secret} (a hex file), {lport}
    (ctl_port) and {args}; ctl's last stdout line, a JSON object (ctl/main 5fada54)."""
    tpl = ctx.params.get("g7250ctl")
    port = (ctx.endpoint.get("radio") or {}).get("connect", {}).get("7251", "x:7251").rsplit(":", 1)[-1]
    cmd = tpl.format(ip=ctx.endpoint["radio"]["ip"], port=port, secret=ctx.params.get("g7250ctl_secret_file", ""),
                     lport=ctl_port(ctx), args=args)
    p = subprocess.run(shlex.split(cmd), capture_output=True, text=True, timeout=timeout)
    try:
        return json.loads(p.stdout.strip().splitlines()[-1]) if p.stdout.strip() else {"exit": p.returncode}
    except (json.JSONDecodeError, IndexError):
        return {"exit": p.returncode, "unparsed": p.stdout[-300:]}


def every_command(ctx) -> list[tuple[str, str]]:
    """(command, ctl args) for every command of Table A1-2, each with a payload that changes nothing lasting where it
    carries one; those that would act (the resets, the returns to stock) are sent while a P2 session runs, so they are
    refused; RESTART, CHANGE_SECRET, the update and the calibration writes have runs of their own."""
    from .mgmt import calibration_payload, config_tlv
    plain = ["IDENTIFY", "GET_STATS", "GET_CHALLENGE", "GET_CONFIG", "READ_LOG", "GET_CALIBRATION", "GET_SENSORS_RAW",
             "UPDATE_STATUS", "END_WRITE_SESSION", "CLEAR_LOG", "UPDATE_ABORT"]
    out = [(c, c) for c in plain]
    out += [("SET_CONFIG", "SET_CONFIG --payload " + config_tlv((6, b"\x00")).hex()),
            ("SWITCH_LEVEL", "SWITCH_LEVEL --payload 01"),
            ("SET_FIRST_SECRET", "SET_FIRST_SECRET"),
            ("SET_CALIBRATION", "SET_CALIBRATION --payload " + calibration_payload({"P-XX-9": b"\x01"}).hex()),
            ("SET_MEASUREMENT_FLAG", "SET_MEASUREMENT_FLAG --payload 0000138819"),
            ("RF_PATH_TEST", "RF_PATH_TEST --payload 0000"),
            ("ROLLBACK", "ROLLBACK")]
    return out


# FACTORY_RESET is accepted while a session runs, armed or keyed (A1.9 list, spec line "RESTART and FACTORY_RESET are
# accepted while armed or keyed"): it is sent last, accepted, and erases the secret (model run of f28c0c4: sent here it
# got 0 and every later authenticated request 32)
LAST = "FACTORY_RESET"
SESSION_ONLY = [("RETURN_TO_STOCK", "RETURN_TO_STOCK"),
                ("ENTER_VENDOR_RECOVERY", "ENTER_VENDOR_RECOVERY"), ("CLEAR_CALIBRATION", "CLEAR_CALIBRATION")]


@test("T-A1-93", own_boot=True, whole=True)
def t_a1_93(ctx: Ctx):
    """g7250ctl against the reference model (A1.1a; A1.4; A1.10; Annex M "Package file"; 0070, 0071, 0074), through
    ctl's bench form (ctl/main 5fada54): params.g7250ctl = "g7250ctl --local-port {lport} bench {ip}:{port}
    --secret-file {secret} {args}", the last stdout line one JSON object {command, status, ids, retransmits, requests,
    reset_done {how} | null, refused {reason}, error}. Judged from the model's net.log (the management datagrams whole)
    and ctl's report:
    - every command of Table A1-2 sent (FACTORY_RESET, RETURN_TO_STOCK, ENTER_VENDOR_RECOVERY and CLEAR_CALIBRATION
      while a P2 session runs, so refused);
    - new requests new ids, a retransmission the same id, command and payload; a dropped GET_STATS reply retransmitted
      every 500 ms, 5 times; one fresh GET_CHALLENGE per authenticated request; CHANGE_SECRET's new secret not in clear;
    - an update with the packages of both slots: UPDATE_BEGIN for the slot not running (tag 23), IDENTIFY after the
      reset (reset_done identify); the five faulty package files refused before UPDATE_BEGIN with their reasons;
    - the replies to RESTART and to UPDATE_ACTIVATE (the same version in both slots) dropped: the reset reported done
      from IDENTIFY or the log, no new request of that command, no 34.
    A failed verify (every block again in order with new ids) has no fixture on the model: a part."""
    import os
    import tempfile
    from .p2 import Host, wait_reachable
    from .t_a2 import netlog_read
    from .t_proposed import cal_read, put_back_calibration
    from .t_update import facts, good_package, newer, secret, updating
    if not ctx.params.get("g7250ctl"):
        raise Skip("needs params.g7250ctl (ctl's bench form, ctl/main 5fada54)")
    for f in ("net.log", "net.drop"):
        ctx.need(f)
    ok_, why = ctl_sum_ok(ctx.params["g7250ctl"])
    ctx.check("the g7250ctl binary matches the .sha256 beside it (ctl's build of 5fada54)", ok_, why)
    if not ok_:
        return
    s = secret(ctx)
    lport = ctl_port(ctx)
    own_file = None
    if not ctx.params.get("g7250ctl_secret_file"):
        # the secret the bench set in the first-secret window, in a file of its own (mode 0600, removed at the end),
        # never a repo file (openg7250, 8 Dec)
        fd, own_file = tempfile.mkstemp(prefix="g7250ctl-secret-", suffix=".hex")
        with os.fdopen(fd, "w") as f:
            f.write(s.hex())
        ctx.params["g7250ctl_secret_file"] = own_file
    try:
        _t_a1_93(ctx, s, lport)
    finally:
        if own_file:
            os.unlink(own_file)
            ctx.params.pop("g7250ctl_secret_file", None)


def _t_a1_93(ctx: Ctx, s: bytes, lport: int):
    import os
    import tempfile
    from .p2 import Host, wait_reachable
    from .t_a2 import netlog_read
    from .t_proposed import cal_read, put_back_calibration
    from .t_mgmt import secret_of
    from .t_update import facts, good_package, updating
    with updating(ctx, s, restart_at_end=False) as u:
        cal0 = cal_read(u)
    ctx.fixture("net.log", action="start")
    # every command
    for name, args in every_command(ctx):
        run_ctl(ctx, args)
    with Host(ctx.net) as h:
        h.start()
        for name, args in SESSION_ONLY:
            r = run_ctl(ctx, args)
            ctx.check(f"{name} while a P2 session runs: refused (not 0)", r.get("status") not in (0, None), f"{r}")
            h.keepalive()
        h.stop()
    # a dropped reply: retransmissions
    ctx.fixture("net.drop", radio_port=7251, command=CMD["GET_STATS"], count=99)
    r = run_ctl(ctx, "GET_STATS")
    ctx.fixture("net.drop", radio_port=7251, command=CMD["GET_STATS"], count=0)
    ctx.check("GET_STATS with every reply dropped: ctl reports no reply (status null)", r.get("status") is None, f"{r}")
    # CHANGE_SECRET there and back: the new secret masked
    with tempfile.TemporaryDirectory() as d:
        new = os.urandom(32)
        nf = os.path.join(d, "new.hex")
        open(nf, "w").write(new.hex())
        r = run_ctl(ctx, f"CHANGE_SECRET --new-secret-file {nf}")
        ctx.eq("CHANGE_SECRET: 0", r.get("status"), 0)
        sent = [q for q in requests_of(netlog_read(ctx), lport) if q["cmd"] == "CHANGE_SECRET"]
        ctx.check("CHANGE_SECRET sends the new secret masked, not in clear (A1.10)",
                  bool(sent) and all(new not in q["payload"] for q in sent), f"{len(sent)} requests")
        back = os.path.join(d, "back.hex")
        open(back, "w").write(s.hex())
        tpl_secret = ctx.params.get("g7250ctl_secret_file", "")
        ctx.params["g7250ctl_secret_file"] = nf
        try:
            r = run_ctl(ctx, f"CHANGE_SECRET --new-secret-file {back}")
        finally:
            ctx.params["g7250ctl_secret_file"] = tpl_secret
        ctx.eq("CHANGE_SECRET back to the bench's secret: 0", r.get("status"), 0)
    # the update: both slots' packages, and the faulty files
    with updating(ctx, s, restart_at_end=False) as u:
        run, other, ver, lay = facts(ctx, u)
    with tempfile.TemporaryDirectory() as d:
        files = []
        for slot in (1, 2):
            img, hdr, nv = good_package(ctx, slot, ver, 930 + slot)
            f = os.path.join(d, f"g7250-slot-{'ab'[slot - 1]}.g7pk")
            open(f, "wb").write(package_file(hdr, img))
            files.append(f)
            if slot == other:
                bad_img, bad_hdr = img, hdr
        for fault in BAD_FILES:
            f = os.path.join(d, f"bad-{fault}.g7pk")
            open(f, "wb").write(package_file(bad_hdr, bad_img, fault))
            n0 = len(requests_of(netlog_read(ctx), lport))
            r = run_ctl(ctx, f"update {f}")
            begun = [q for q in requests_of(netlog_read(ctx), lport)[n0:] if q["cmd"] == "UPDATE_BEGIN"]
            ctx.check(f"a package file with a wrong {fault.replace('_', ' ')}: refused before UPDATE_BEGIN, reason "
                      f"'{fault}'", (r.get("refused") or {}).get("reason") == fault and not begun, f"{r}, {len(begun)} BEGIN")
        n0 = len(requests_of(netlog_read(ctx), lport))
        r = run_ctl(ctx, "update " + " ".join(files), timeout=900)
        qs = requests_of(netlog_read(ctx), lport)[n0:]
        begin = next((q for q in qs if q["cmd"] == "UPDATE_BEGIN"), None)
        ctx.eq(f"the update picks the package for the slot not running ({other}; tag 23)",
               None if begin is None or len(begin["payload"]) < 54 else begin["payload"][1 + 52], other)
        act = [i for i, q in enumerate(qs) if q["cmd"] == "UPDATE_ACTIVATE"]
        ctx.check("after UPDATE_ACTIVATE's reset, IDENTIFY confirms it (an IDENTIFY sent after it; reset_done identify)",
                  bool(act) and any(q["cmd"] == "IDENTIFY" for q in qs[act[-1]:])
                  and (r.get("reset_done") or {}).get("how") == "identify", f"{r.get('reset_done')}")
    wait_reachable(ctx, "the update", 40)

    def dropped_reset(label: str, cmd: str, args: str, timeout: float = 120):
        n0 = len(requests_of(netlog_read(ctx), lport))
        ctx.fixture("net.drop", radio_port=7251, command=CMD[cmd], count=99)
        try:
            r = run_ctl(ctx, args, timeout=timeout)
        finally:
            ctx.fixture("net.drop", radio_port=7251, command=CMD[cmd], count=0)
        ent = netlog_read(ctx)
        qs = requests_of(ent, lport)[n0:]
        ids = {q["id"] for q in qs if q["cmd"] == cmd}
        ctx.check(f"{label}: the reset reported done from IDENTIFY or the log (reset_done)",
                  (r.get("reset_done") or {}).get("how") in ("identify", "log"),
                  f"{r.get('reset_done')}; ctl: status {r.get('status')}, error {r.get('error')}, "
                  f"{[(q.get('command'), q.get('sends'), q.get('status')) for q in r.get('requests', [])][-8:]}")
        ctx.eq(f"{label}: no new {cmd} request (one id, its retransmissions only)", len(ids), 1)
        ctx.eq(f"{label}: no reply with 34", [x for x in replies_of(ent, lport) if x["status"] == 34], [])
        wait_reachable(ctx, label, 40)

    dropped_reset("RESTART with its replies dropped", "RESTART", "RESTART")
    with updating(ctx, s, restart_at_end=False) as u:
        run, other, ver, lay = facts(ctx, u)
    with tempfile.TemporaryDirectory() as d:
        img, hdr, nv = good_package(ctx, other, (ver[0], ver[1], (ver[2] - 1) & 0xFFFF), 940)  # its version: ver
        ctx.eq("the package for the same-version case carries the running version", tuple(nv), tuple(ver))
        ctx.notes.append(f"same-version case: slot {run} running, the package for slot {other}, version {ver}")
        f = os.path.join(d, "same-version.g7pk")
        open(f, "wb").write(package_file(hdr, img))
        dropped_reset("UPDATE_ACTIVATE with its replies dropped, the same version in both slots", "UPDATE_ACTIVATE",
                      f"update {f}", timeout=900)
    # the whole run: ids, retransmissions, challenges, every command
    reqs = requests_of(netlog_read(ctx), lport)
    ctx.eq("new requests get new ids; a retransmission repeats id, command and payload (A1.4)", judge_ids(reqs), [])
    ctx.eq("each authenticated request uses one fresh challenge (A1.10)", judge_challenges(reqs), [])
    stats = [q["id"] for q in reqs if q["cmd"] == "GET_STATS"]
    ctx.eq("the GET_STATS with its replies dropped: every 500 ms, 5 times (A1.4)",
           judge_retransmits(reqs, {stats[-1]} if stats else set()), [])
    sent = {q["cmd"] for q in reqs} | {LAST}  # FACTORY_RESET: sent last, checked on its own
    ctx.eq("every command of Table A1-2 sent", sorted(set(CMD) - sent), [])
    with updating(ctx, s, restart_at_end=False) as u:
        put_back_calibration(ctx, u, cal0)
    # FACTORY_RESET last: accepted (0), the reset confirmed, the secret erased; the bench sets a new first secret
    r = run_ctl(ctx, LAST)
    ctx.eq("FACTORY_RESET (last, a session not needed to refuse it): 0", r.get("status"), 0)
    ctx.check("FACTORY_RESET: the reset reported done from IDENTIFY or the log (reset_done)",
              (r.get("reset_done") or {}).get("how") in ("identify", "log"), f"{r.get('reset_done')}")
    wait_reachable(ctx, "FACTORY_RESET", 40)
    ctx.endpoint.get("_learned", {}).pop("secret", None)
    try:
        secret_of(ctx)  # the first-secret window open again after the reset (A1.6a): a new secret for later tests
    except Skip as e:
        ctx.notes.append(f"after FACTORY_RESET no new secret set: {e}")
    ctx.eq("FACTORY_RESET sent", [q["cmd"] for q in requests_of(netlog_read(ctx), lport) if q["cmd"] == LAST][:1], [LAST])
    ctx.part("after a failed verify every block again in order with new ids: no fixture makes the model's verify fail "
             "once")
