#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
"""Recording UDP relay between an openHPSDR Protocol 2 host and a G7250 (radio, emulator or
reference model), to see what a host sends. It changes no packet: every datagram is forwarded
byte for byte, and logged.

The host reaches "the radio" at LISTEN:p+LISTEN_OFFSET for each radio port p of --ports. Each host
socket (address and port) gets its own relay port from --source, so the target sees one owner per
host socket, as on a LAN. The relay forwards to TARGET:p+OFFSET, and sends the target's answers
back to the host from LISTEN:p+LISTEN_OFFSET, so the host sees them come from the radio port.

The target is 127.0.0.1 unless --target is given: the relay forwards to an address that is not
loopback (a radio on the LAN) only when told to explicitly.

Start the relay before the host: a host that starts first sends its set-up packets (General,
DDC-specific, DUC-specific) to ports nobody listens on yet, and they are lost, not logged.

Log, one line per datagram, both ways:
    <seconds since start> <H>R|R>H> <radio port> <host ip:port> <relay port> <length> <hex>
scripts/p2-capture-check.py reads it.

Examples:
  # a reference model at base 14000 taking host ports 23010-23019, the relay at base 41000
  p2-relay.py --log cap.log --listen-offset 41000 --offset 14000 --source 23010-23019 --seconds 90
  # a radio on the LAN (explicit target), the relay on the spec ports of this host's loopback
  p2-relay.py --log cap.log --target 192.168.1.20 --offset 0 --source 40000-40009
"""
import argparse, ipaddress, select, socket, sys, time


def ports(spec):
    out = []
    for part in spec.split(","):
        a, _, b = part.partition("-")
        out += list(range(int(a), int(b or a) + 1))
    return out


def main():
    p = argparse.ArgumentParser(description=__doc__.split("\n\n")[0], formatter_class=argparse.RawDescriptionHelpFormatter, epilog=__doc__.split("\n\n", 1)[1])
    p.add_argument("--log", required=True, help="capture file to write")
    p.add_argument("--offset", type=int, required=True, help="the target's radio port p is at p + OFFSET (0 for a radio)")
    p.add_argument("--source", required=True, help="relay ports towards the target, one per host socket (the target's host range), e.g. 40000-40009")
    p.add_argument("--target", default="127.0.0.1", help="the target's address (default 127.0.0.1; anything else only when given)")
    p.add_argument("--listen", default="127.0.0.1", help="where the host reaches the relay (default 127.0.0.1)")
    p.add_argument("--listen-offset", type=int, default=0, help="the host reaches radio port p at p + N (default 0: the spec ports)")
    p.add_argument("--ports", default="1024-1035,7250,7251", help="radio ports to relay (default 1024-1035,7250,7251)")
    p.add_argument("--seconds", type=float, default=0, help="stop after S seconds (default 0: run until killed)")
    a = p.parse_args()

    loopback = ipaddress.ip_address(a.target).is_loopback
    source_host = "127.0.0.1" if loopback else "0.0.0.0"
    radio = {}  # radio port -> socket the host talks to
    for rp in ports(a.ports):
        s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        s.bind((a.listen, rp + a.listen_offset))
        radio[rp] = s
    free = ports(a.source)
    relay_of = {}  # host address -> relay socket
    host_of = {}  # relay socket -> host address
    log = open(a.log, "w", buffering=1)
    t0 = time.time()

    def note(direction, rp, host, relay_port, data):
        log.write(f"{time.time() - t0:.6f} {direction} {rp} {host[0]}:{host[1]} {relay_port} {len(data)} {data.hex()}\n")

    print(f"p2-relay: radio ports {a.ports} at {a.listen}+{a.listen_offset}, target {a.target}+{a.offset}, log {a.log}", file=sys.stderr)
    while not a.seconds or time.time() - t0 < a.seconds:
        socks = list(radio.values()) + list(host_of)
        ready, _, _ = select.select(socks, [], [], 0.2)
        for s in ready:
            data, frm = s.recvfrom(65535)
            if s in host_of:
                # From the target to a relay port: back to its host from the radio port.
                rp = frm[1] - a.offset
                host = host_of[s]
                note("R>H", rp, host, s.getsockname()[1], data)
                if rp in radio:
                    radio[rp].sendto(data, host)
                else:
                    log.write(f"# answer from target port {frm[1]} (radio port {rp}) not relayed\n")
                continue
            rp = s.getsockname()[1] - a.listen_offset
            r = relay_of.get(frm)
            if r is None:
                if not free:
                    log.write(f"# no free relay port for host {frm[0]}:{frm[1]}; dropped\n")
                    continue
                r = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
                r.bind((source_host, free.pop(0)))
                relay_of[frm] = r
                host_of[r] = frm
            note("H>R", rp, frm, r.getsockname()[1], data)
            r.sendto(data, (a.target, rp + a.offset))


if __name__ == "__main__":
    main()
