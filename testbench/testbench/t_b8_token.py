"""T-B8-17: the last TX_ARM_TOKEN before a reset differs from the first token after it (B10.2 item 5), on the reference
model with forced token values (token.set, model only: the stored boot counter and the per-boot counter). On the
emulator and the radio a part: the forced counter is the reference model's only (no firmware hook).

MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST.
"""
from __future__ import annotations

from .core import Ctx, PartSkip, test
from .p2 import ARM_MAGIC, PORT_REG, Host, need_token, parse_regs, wait_reachable

TOKEN_FIX = "token.set"
NEVER = (0, 0xFFFF_FFFF, ARM_MAGIC)  # B10.2 item 5
# (label, boot_counter, n): the boot's tokens at the edges before a reset (the 16-bit part, then the whole counter, wraps
# at the next start)
AT_RESET = [("a) boot counter 0xFFFF, n 0", 0xFFFF, 0), ("b) boot counter 0xFFFFFFFF, n 0", 0xFFFF_FFFF, 0)]
# (label, boot_counter, n): the next candidate is one item 5 forbids, judged within the boot
IN_BOOT = [("c) boot counter 0xFFFF, n 0xFFFE: the candidate 0xFFFFFFFF", 0xFFFF, 0xFFFE),
           ("d) boot counter 0x4737, n 0x5457: the candidate ARM_MAGIC", 0x4737, 0x5457)]


def token_ok(t) -> bool:
    return t is not None and t not in NEVER


def session_token(ctx) -> int:
    """A P2 session's TX_ARM_TOKEN from its start push; the session is then ended (which makes a new token, A3.2
    exception 3), so that the next host starts a session, not a takeover."""
    with Host(ctx.net) as h:
        h.start()
        pairs = sum((parse_regs(d) for _, d, _ in h.recv(0.3, PORT_REG)), [])
        t = need_token(ctx, h, pairs)
        h.stop()
        h.recv(0.1)
    return t


def forced(ctx, bc: int, n: int) -> int:
    """token.set, then a session ended: the token made from the forced counters, read back (the token in force)."""
    ctx.fixture(TOKEN_FIX, boot_counter=bc, n=n)
    session_token(ctx)
    return (ctx.fixture(TOKEN_FIX, read=True) or {}).get("token")


def resets(ctx):
    """(label, a function that resets the radio): RESTART, a processor watchdog reset, a power cycle."""
    from .t_update import secret, updating

    def restart():
        with updating(ctx, secret(ctx)):
            pass  # RESTART at the end (A1.9), then reachable

    def fixture(op):
        def go():
            ctx.fixture(op)
            wait_reachable(ctx, op, 40)
        return go
    return [("RESTART", restart), ("a processor watchdog reset", fixture("reset.wdt")),
            ("a power cycle", fixture("power.cycle"))]


@test("T-B8-17", whole=True)
def t_b8_17(ctx: Ctx):
    """B10.2 item 5: the last TX_ARM_TOKEN before a RESTART, a processor watchdog reset and a power cycle differs from
    the first token after each, with the boot's tokens forced to the edges (token.set: the 16-bit part of the boot
    counter wrapping at the start, and the whole counter); within a boot the candidates 0xFFFFFFFF and ARM_MAGIC are
    skipped; no token is 0, 0xFFFFFFFF or ARM_MAGIC."""
    if TOKEN_FIX not in ctx.endpoint.get("fixtures", []):
        raise PartSkip("the forced counter: reference model only (token.set; no firmware hook)")
    for f in ("reset.wdt", "power.cycle"):
        ctx.need(f)
    try:
        for kind, reset in resets(ctx):
            for label, bc, n in AT_RESET:
                last = forced(ctx, bc, n)
                ctx.check(f"{kind}, {label}: the last token before it is from the forced counters (high half 0xFFFF)",
                          token_ok(last) and last >> 16 == 0xFFFF, f"{last:#010x}" if last is not None else "none")
                reset()
                first = session_token(ctx)
                ctx.check(f"{kind}, {label}: the first token after it differs from the last before, and is none of 0, "
                          "0xFFFFFFFF, ARM_MAGIC", token_ok(first) and first != last,
                          f"before {last}, after {first}")
        for label, bc, n in IN_BOOT:
            prev = (ctx.fixture(TOKEN_FIX, read=True) or {}).get("token")
            t = forced(ctx, bc, n)
            ctx.check(f"{label} skipped: the token made is none of 0, 0xFFFFFFFF, ARM_MAGIC and differs from the previous",
                      token_ok(t) and t != prev, f"previous {prev}, now {t}")
            ctx.eq(f"{label}: a session start gives that token", session_token(ctx), t)
    finally:
        ctx.fixture("power.cycle")  # the watchdog reset's fault (WDT_RESET_AT_START) not carried into the next test
        wait_reachable(ctx, "a power cycle at the test end", 40)
