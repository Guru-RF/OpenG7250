# 0111 — The radio's own subnet while link-local

- Status: accepted (ON8ST, 2026-12-05, "accept every proposed decision as the answer sheet recommends", relayed by the openg7250 session); proposed 2026-12-01. From a test-bench question (openg7250-tb, on
  spec/draft abde78a, T-B11-12 on the emulator).
- Date: 2026-12-01
- Builds on: 0022 §49 (sources outside the subnet), 0035 (DHCP with link-local fallback), 0039
  addendum SQ-F2-2 (Set IP from any source while link-local); [RFC3927].
- Question for ON8ST: while the radio uses an IPv4 link-local address, does every source on the
  link count as inside the radio's own subnet for C&C, DUC I&Q and memory-mapped packets (yes =
  (a))?

## Context

B11.15: the G7250 MUST discard every C&C, DUC I&Q and memory-mapped packet "whose source
address is outside the radio's own subnet (address and netmask of A1.6 C-1)". In DHCP mode with
the link-local fallback (A1.11; 0035), C-1 holds no address, so the text does not say what the
subnet is while the radio is link-local. B3.9 (0039) accepts Set IP "from any source while the
radio uses an IPv4 link-local address [RFC3927], since a link-local radio is reachable only on
its own link", but only for Set IP. On the emulator, the image answered C&C and register packets
from 10.99.0.20 while on 169.254.x.x; the bench judges T-B11-12 on a static address only until
this is settled (tb 9a202ef).

B11.15 exists so that "a host behind a router cannot open a P2 session" (0022 §49). While the
radio is link-local, no router forwards a packet to or from it ([RFC3927] section 2.7), so every
packet that reaches it comes from its own link; a host on that link with a routable address may
talk to it directly ([RFC3927] section 2.11), as in a direct cable to a PC with a static
address.

## Decision (proposed default, (a))

1. While the radio uses an IPv4 link-local address, a source address of any value counts as
   inside the radio's own subnet for B11.15: C&C, DUC I&Q and memory-mapped packets are taken
   from any source, as Set IP is (B3.9). The other rules (owner, takeover, set-up, B5.1a, B11)
   are unchanged.
2. With a leased or static address the subnet is the address and netmask in use, as now.
3. The same reading holds for the other "own subnet" rules while link-local: management
   requests (A1.10) and TCI connections (A1.6 C-7 and its empty default), so that one host on
   the link can use every level.

## Alternatives considered

- (b) The link-local subnet is 169.254.0.0/16 ([RFC3927]); a host on the link with a routable
  address is outside it, gets discovery answers only, and must first move the radio with Set IP
  by limited broadcast (B3.9) or give itself a link-local address. Closer to the present text;
  the direct-cable case with a static PC address then needs that extra step. B3.9's link-local
  exception for Set IP stays.

## Cost

- None beyond the text; one condition in the source check.

## Consequences

- Spec B11.15 (the subnet while link-local), A1.10 and A1.6 C-7 under item 3; tests T-B11-12 (a
  case while link-local, with an expected result per option), T-A1-12.

## Sources

- Spec A1.6 C-1 and C-7, A1.10, A1.11, B3.9, B11.15, Annex X1 D29; decisions 0022 §49, 0035,
  0039 addendum; [RFC3927] sections 2.7, 2.11.
