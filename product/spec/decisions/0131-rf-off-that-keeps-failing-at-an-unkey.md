# 0131 — An RF off that keeps failing at an unkey

- Status: accepted (ON8ST, 2026-12-09, "akkoord met al je voorstellen": (a), relayed by the
  openg7250 session); proposed 2026-12-08. From fw-m2's question K2a, relayed by the openg7250
  session; reading by this session the same day.
- Date: 2026-12-08
- Builds on: A3.9a items 1, 1a, 1b and 4 (RF gone, its bound `t_reset_wait`, the order at an
  unkey), A3.5 (fault state), Table B8-3 code 19 `INTERNAL_ERROR`, A3.6 "Unexpected stop of the
  firmware" (the safe-state levels of Table A3-6b within 20 µs, without relying on a peripheral),
  0116 (`t_rf_off` as the measured decay bound), 0075; [HIS] HIS 85 (the RF control pins, the
  bias and PB14).
- Question for ON8ST: when the FPGA write that turns RF off at an unkey keeps failing, may the
  radio take the PA bias and PB14 to their safe levels at once, before RF is known gone, and then
  end the unkey within the bound of item 1a (yes = (a))?

Applied (2026-12-09, at acceptance, 4533a7a): A3.9a item 1c, Table B8-3 code 19, test T-A3-80.
Since then: the bias first, the fault entry right after and before SEND is released (44d715b).

## Context

At an unkey the firmware first writes RF off to the FPGA, waits for RF gone (A3.9a item 1:
`P_rf_off` or the guard time `t_rf_off`), then releases SEND, and the bias, chain A and the T/R
relay return to their safe levels once RF is gone (item 4). fw-m2 asks what happens when the RF
off write fails on every retry (the bus permit gone, a bus that keeps refusing). fw today holds
SEND, the T/R relay and the bias until the write succeeds.

In threshold mode a reading below `P_rf_off` ends the wait, and item 1a bounds it at
`t_reset_wait`. In guard mode there is no reading: "`t_rf_off` after the unkey" has no start if
the unkey's RF off never took effect, and the DUC may still drive the PA.

Holding SEND and the bias keeps the PA biased while the DUC may still drive it: a transmission
nobody can end short of a reset, which A3.5 does not let the radio make by itself. Releasing SEND
and the T/R relay at a time bound while RF may still be present switches relays under RF, which
A3.9a exists to prevent. The bias and PB14 do not depend on the FPGA bus, and A3.6 already puts
them at their safe levels first when the firmware cannot trust its peripherals.

## Decision ((a), accepted 2026-12-09)

1. A failed RF off write is `INTERNAL_ERROR` (Table B8-3 code 19, class 2), as a failed DAC write
   is (A3.5): the fault state is entered at the first failure, with its log entry (`rf-off`).
2. The firmware then takes the PA bias (DAC channels 2, 7, 8) and PB14 to their safe levels of
   Table A3-6b at once, ahead of RF gone. This is the one exception to item 4's order, where the
   bias returns only once RF is gone: here the bias is the means of ending RF.
3. RF gone then counts from that moment: in guard mode `t_rf_off` after the bias reaches its safe
   level; in threshold mode a reading below `P_rf_off`. Then SEND is released and the T/R relay
   and chain A return as usual. The firmware may keep retrying the RF off write meanwhile.
   Note (fw-m2, 2026-12-08): when the unkey ends because RF is measured gone (threshold mode)
   or `t_rf_off` has passed (guard mode) while the RF off write still fails, the write is still
   owed. The firmware keeps retrying it after the unkey has ended, until it succeeds or a reset,
   and meanwhile never writes the FPGA's transmit enable again (no write that could turn RF on);
   the fault state of item 1 already refuses every arm and key.
4. The bound of item 1a stays: if in threshold mode forward power is still at or above `P_rf_off`
   at `t_reset_wait`, `RF_NOT_KEYED` is raised as item 1a says, and relays do not move while RF is
   present.
5. Spec text: a new item 1c in A3.9a and a test (emulator, keyed: the RF off write made to fail
   on every retry; the bias and PB14 at their safe levels before SEND is released; SEND released
   `t_rf_off` after the bias in guard mode; `INTERNAL_ERROR` with its log entry).

Whether bias and PB14 at their safe levels remove all RF is a hardware fact (HIS 85, P-SEN-3's
leakage); if the HIS shows they do not, this decision is opened again.

## Alternatives considered

- (b) Hold SEND, the T/R relay and the bias until the write succeeds or a reset: a transmission
  that only a reset ends, and the radio may not reset itself to clear a fault (A3.5).
- (c) A time bound only (`t_reset_wait`), then release SEND and the T/R relay with the bias still
  on: relays may switch under RF.
- (d) Enter the A3.6 safe state at once, every RF control pin including SEND and the T/R relay,
  as for an unexpected stop: fastest, but it switches relays under RF where (a) need not.

## Cost

- Spec text: A3.9a item 1c; Table B8-3 code 19's text gains the RF off write; one test id.
- Firmware (fw-m3, fw-m2): the bias and PB14 path on a failed RF off, the guard time from it.
- tb and emu: a fixture that fails the RF off write; the test.

## Consequences

- Applied as above. Until the freeze rule holds the radio does not key on the air, so the path
  is run on the emulator only (`emu-keys`, 0129).

## Sources

- Spec A3.9a items 1, 1a, 1b, 4; A3.5; A3.6 "Unexpected stop of the firmware"; Table A3-6b;
  Table B8-3; decisions 0075, 0116; [HIS] HIS 85; fw-m2's question K2a relayed by the openg7250
  session (2026-12-08).
