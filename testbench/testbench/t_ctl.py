"""T-A1-93: g7250ctl (ctl's management tool, A1.1a) against the reference model. The bench runs it through the
endpoint's params.g7250ctl (a command template, below) and judges its traffic from the model's net.log, with the
management datagrams whole (net.log `data` for port 7251), and the dropped replies from the model's net.drop. What
ctl must provide is in the docstring of t_a1_93.

GPL-3.0-or-later, (c) 2026 ON8ST.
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


def run_ctl(ctx, args: str, timeout: float = 120) -> dict:
    """params.g7250ctl formatted with {ip}, {port} (the model's management port), {secret} (a hex file) and {args};
    its stdout is one JSON object (what ctl must give: below)."""
    tpl = ctx.params.get("g7250ctl")
    port = (ctx.endpoint.get("radio") or {}).get("connect", {}).get("7251", f"x:{7251}").rsplit(":", 1)[-1]
    cmd = tpl.format(ip=ctx.endpoint["radio"]["ip"], port=port, secret=ctx.params.get("g7250ctl_secret_file", ""),
                     args=args)
    p = subprocess.run(shlex.split(cmd), capture_output=True, text=True, timeout=timeout)
    try:
        return json.loads(p.stdout.strip().splitlines()[-1]) if p.stdout.strip() else {"exit": p.returncode}
    except (json.JSONDecodeError, IndexError):
        return {"exit": p.returncode, "unparsed": p.stdout[-300:]}


@test("T-A1-93", whole=True)
def t_a1_93(ctx: Ctx):
    """g7250ctl against the reference model (A1.1a; Annex M "Package file"; 0070, 0071, 0074): every command of
    Table A1-2 sent; ids, retransmissions (500 ms, 5 times; 16 s for flash work) and one fresh challenge per
    authenticated request judged from net.log; the dropped replies of RESTART and UPDATE_ACTIVATE (net.drop) reported
    as resets done from IDENTIFY and the log, with no new request and no 34.

    What ctl must provide (asked through openg7250): params.g7250ctl, a command template with {ip}, {port}, {secret},
    {args}; for {args} "<COMMAND> [options]" one run per command of Table A1-2 (update: "update <package file>"), whose
    last stdout line is a JSON object: {"command", "status" (the reply's), "ids" (the request ids it used),
    "retransmits", "reset_done" (for RESTART and UPDATE_ACTIVATE: true and "how": "identify" or "log"),
    "refused" (for a package file it refuses before UPDATE_BEGIN: the reason)}. The model's side (mine): net.log with
    the management datagrams whole, net.drop {radio_port: 7251, command, count} dropping replies."""
    if not ctx.params.get("g7250ctl"):
        raise Skip("needs params.g7250ctl (ctl's tool, a command template; asked of ctl)")
    for f in ("net.log", "net.drop"):
        ctx.need(f)
    ctx.fixture("net.log", action="start")
    from .t_a2 import netlog_read
    results = {}
    for cmd in ("IDENTIFY", "GET_STATS", "GET_CONFIG", "READ_LOG", "GET_CALIBRATION"):
        results[cmd] = run_ctl(ctx, cmd)
        ctx.eq(f"g7250ctl {cmd}: status 0", results[cmd].get("status"), 0)
    ctx.fixture("net.drop", radio_port=7251, command=CMD["GET_STATS"], count=99)
    r = run_ctl(ctx, "GET_STATS")
    ctx.check("a GET_STATS whose replies are all dropped: ctl reports no reply", r.get("status") is None, f"{r}")
    ctx.fixture("net.drop", radio_port=7251, command=CMD["GET_STATS"], count=0)  # drops end
    reqs = requests_of(netlog_read(ctx))
    ctx.eq("new requests get new ids; a retransmission repeats id, command and payload (A1.4)", judge_ids(reqs), [])
    ctx.eq("each authenticated request uses one fresh challenge (A1.10)", judge_challenges(reqs), [])
    last = next((q["id"] for q in reversed(reqs) if q["cmd"] == "GET_STATS"), None)  # the run whose replies dropped
    ctx.eq("the dropped GET_STATS retransmitted every 500 ms, 5 times (A1.4)",
           judge_retransmits(reqs, {last} if last is not None else set()), [])
    ctx.part("every command of Table A1-2, the update flow (tag 23, a failed verify, IDENTIFY after the reset), the "
             "package-file refusals, CHANGE_SECRET's mask and the dropped RESTART and UPDATE_ACTIVATE replies: "
             "built once ctl's report shape is agreed")
