# 0117 — A MAC address when the CH394 gives none

- Status: accepted (ON8ST, 2026-12-05, "0117 (a)", relayed by the openg7250 session); proposed 2026-12-05. From a firmware question (fw/v2-m1 69f0603, the M1
  gap list, point 5), relayed by the openg7250 session.
- Date: 2026-12-05
- Builds on: 0003 (the MAC suffices, no serial number), B3.6, P-NET-2; [HIS] HIS 40.
- Question for ON8ST: when the CH394 gives no usable MAC address, does the radio use a locally
  administered address derived from the MCU's unique device id, logged (yes = (a))?

## Context

B3.6: the discovery reply carries the MAC address the G7250 uses on the link, and it MUST be unique
per unit, because a host tells radios apart by it and addresses Set IP by it. The CH394 provides
the address in its own registers, and leaves the factory with an IEEE-assigned address burned in
([HIS] HIS 40, VERIFIED from the datasheet); whether it is unique per unit is P-NET-2 (HIS-15),
whose placeholder is "the CH394 value is used as it is".

The spec says nothing for a CH394 that gives no usable address: all zeros, all ones, or a group
(multicast) address. fw has a fallback from the MCU's unique id. Without a rule, such a radio
either answers with an address no host can use, or each firmware picks its own way, so the same
radio could show different addresses under two builds.

## Decision (proposed default, (a))

1. A CH394 address is usable unless it is all zeros, all ones, or has the group bit (bit 0 of the
   first byte) set.
2. If it is not usable, the radio uses a locally administered unicast address (first byte bit 1
   set, bit 0 clear) derived from the MCU's unique device id by a fixed function of the firmware,
   so that the same unit gives the same address at every start and under every build of this
   firmware (T-B3-09). It is written to the CH394 and used on the link, in the discovery reply and
   in `IDENTIFY` alike.
3. The radio logs the fallback once per start (A1.7), with the CH394 value it rejected.
4. P-NET-2's placeholder becomes: the CH394 value is used as it is, or the fallback of this
   decision.

## Alternatives considered

- (b) No fallback: a radio without a usable CH394 address does not bring the network up and
  logs it. It can then only be recovered through the controller.
- (c) Leave it to the firmware. Then the address may differ between builds, and B3.6's uniqueness
  rests on an unwritten choice.

## Cost

- Spec text: B3.6 (a paragraph), Table P-1 P-NET-2 (the placeholder), a log entry (A1.7), and one
  test: with the model's CH394 address set to all zeros, the discovery reply carries a locally
  administered unicast address, the same after a restart, and the log holds the fallback.
- Firmware: the fixed derivation (fw has one) and the log entry.

## Consequences

- Spec B3.6, Table P-1 P-NET-2, A1.7 (the log entry), Annex X3 (one T-B3 test).
- None for hosts: a locally administered address is a valid unicast MAC.

## Sources

- Spec B3.6, A1.7, Table P-1 (P-NET-2); [HIS] HIS 40 (MAC address, F2-Q3); decision 0003; IEEE 802
  address bits (group bit, local bit); the firmware question (fw/v2-m1 69f0603), as relayed.
