# HIS gate review 166: fw/v2-m4 9e0edb2e..6e2488be (code part)

Date: 2026-12-20. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.
More fw commits and the image set will follow as addenda.

## Range and gaps

| Range | Start cleared in | Commits | Merges | Files | On origin |
|---|---|---|---|---|---|
| fw/v2-m4 9e0edb2e..6e2488be | review 165 | 6 | 0 | 12 (+480 -23) | 6e2488be |

9e0edb2e is an ancestor of 6e2488be, and all six commits are by on8st. The range does not touch
product/spec.

The fw cites T-A3-81 from spec/draft ab24d9bf. The gate has not cleared spec past 7f13ee4f:
7f13ee4f..ab24d9bf holds 415d532d, b7b86d0f, 96e2fd4a (0145), 0b7de805 and ab24d9bf. This review
does not depend on that range, but it needs its own review.

## The commits

- **66921323:** a keypath host test (T-A3-51): a CWX dot released before its key lands is not
  keyed, and one held until then is. The "14 MHz" and "t_settle 20 ms" are test values. The test
  file already used 14 MHz as a band at 9e0edb2e, and t_settle is the spec's P-RF-2 parameter.
- **ed82ae51:** the DRDY service reads the FPGA bus straight into the sample ring
  (Ring::push_with), with no scratch copy.
  - A block that is late, skipped or finds the ring full is still read over the bus into the
    scratch buffer. The bus cycle is unchanged: one RxIq command and one read of the same length.
  - No HIS 80 bus fact is touched. The gate (fpga_gate::Command::RxIq) is unchanged.
- **fa0e3a20:** the read_bounds keyed model. Test only.
- **1c41da30:** the CH394 driver (see "The driver change" below).
- **6e592b53:** packet_power in one pass per segment, in fwd_window. Product logic. The constant
  0x2545_F491_4F6C_DD1D is a test PRNG multiplier, already in ddc.rs at 9e0edb2e.
- **6e2488be:** the safety tick (see "Where the safety tick runs" below).

## The driver change (1c41da30): the chip assumptions

The plain udp_send now does what udp_send_deferred has done since review 66: it reads Sn_TX_FSR
once, and it writes Sn_DIPR and Sn_DPORT only when the destination changes.

- **One SEND at a time per socket (HIS 40, VERIFIED, datasheet send flow).**
  - The driver waits for the last SEND to end (previous_send) before it reads the free size, so
    Sn_TX_FSR can only rise while it is read.
  - With the datasheet's big-endian layout, a burst read takes the MSB first. On a rising value
    that can only give a value at or below the true one, so a torn read refuses a datagram that
    would have fitted and never overruns the buffer. This is the argument review 66 passed.
  - A datagram larger than the free size is refused with nothing written, and the new model test
    shows it. **Passes.**
- **Sn_DIPR and Sn_DPORT keep what the host wrote.** This is **not** a HIS fact. It is fw-m2's H1,
  open as **HIS-21** in HIS 90 (review 65). Review 66 passed the same cache for the deferred send,
  because the assumption is written down as unproven, kept to write_dest by a layout guard, and
  cleared at every open, close, soft reset and failed write. All of that still holds, and the
  plain send uses the same cache. **Passes.**
  - Note: the cache now covers every datagram the radio sends: the status packet, the pushes, the
    management replies and discovery. If HIS-21 comes out the other way, the failure is a datagram
    sent to a stale destination. That is not a TX-safety failure. HIS-21's radio check (read
    Sn_DIPR and Sn_DPORT back after UDP receives and after an ARP) now matters to more of the
    product and should be on the first radio day's list.
- **TX_WR** is still read each time, since its owner is not stated in the HIS. This is right.

## Where the safety tick runs (6e2488be)

read_hp_drained, after its first 1027 read, runs tick_key and then tick_limits whenever the last
safety tick ended 2.5 ms or more ago. Each part has a 1027 check after it, and "DDC0 first" is
judged after them.

- **ek26's order** inside tick_limits is unchanged. The layout guard keeps the order and the
  single place where safety_tick_us is set. **Passes.**
- **TX safety:** the keyed timeout and the Table A3-2 actions now run at most about 5 ms apart
  under load (the read_bounds Keyed test), where before they could run 48 to 62 ms apart. This
  improves A3.10. Nothing that keys or arms is added. **Passes.**
- **0132's CH394 reset order: finding F1.**

### F1: after a CH394 reset, the safety tick can push STREAM_STATUS before the session has ended

0132 (fw-m4's reading, net.rs chip_reset_link_down): after a reset from any path, "the session
has ended before anything more goes to the owner: no status packet, push or DDC0 packet after the
reset".

The pass after a reset runs in this order (net.rs at 6e2488be):

1. The top of the pass calls chip_reset_link_down. This only sets p2.link_ok = false
   (P2::set_link). The session still runs, and its owner is still set.
2. The first read_hp of the pass follows. It runs before p2.tick.
3. In read_hp_drained, the safety tick is due: the reset took 200 ms to 1.2 s, far over 2.5 ms.
   So tick_key and tick_limits run.
4. tick_limits always calls update_stream_status. stream_status() takes link_ok as an input, so
   with link_ok false the value differs from the one held.
5. update_stream_status sends a STREAM_STATUS push to session.register_destination(). That is
   the owner, because the session has not ended yet.
6. Only then does p2.tick (the session tick) end the session on the link loss.

So a push goes to the owner after the reset, against 0132. tick_key can do the same when its
state changes, through sync_tx_state and update_stream_status.

- fw-m4 fixed the same class of bug in the High Priority path (73a5ed6f): P2::cnc first ends the
  running session when link_ok is false (session.end_on_link_down) and then acts on the packet.
  The safety tick has no such guard.
- The layout guard for 0132 checks that chip_reset_link_down comes before every p2.tick. It does
  not see a send from a check that runs before p2.tick.
- **Not a HIS matter, and not a TX-safety matter.** The unkey and the limits still act. This is
  the 0132 order that openg7250 asked the gate to look at.
- **Fix, fw-m4's choice:**
  - the cnc guard at the start of tick_key: when link_ok is false, end the session with
    session.end_on_link_down and its events, before anything is sent;
  - or keep the session sends out of the safety tick until the pass's p2.tick has run after a
    reset.

  Either fix also needs a host or layout test: after a chip reset, no push before the session
  end. The safety actions themselves must still run in that pass.

## Checks

- **Token scan** (.work/clean-room/r166):
  - Diff: Sn_TX_FSR, Ch394, HIS 40, 14 MHz and a hex PRNG constant. All of them are terms or
    values fw already used at 9e0edb2e, and are explained above.
  - Commit messages: Sn_ ×4, ch394/CH394 ×3, HIS 40 ×1, DMA ×1. These are the same cleared terms.
  - No pin, no register value from stock, and no stock sequence.
- **Safety (0023, 0025):** no installation path, boot stage, option byte or EEPROM write is
  touched. The TX lock is unchanged.
- **Full line,** repo g7250-fw-m4, files .work/logs/rgate-test-<id>.log for 66921323, ed82ae51,
  fa0e3a20, 1c41da30, 6e592b53 and 6e2488be. Each shows test result: ok ×285, FAILED 0,
  FULL-LINE-OK, rgate: ended DONE code 0, and an ==COMMIT== line and rgate-job line that match
  the commit.

## Verdict

The HIS checks pass for fw/v2-m4 9e0edb2e..6e2488be (code part): no HIS fact taken beyond the
cleared HIS, HIS-21 handled as review 66 passed it, and no stock behaviour.

**One finding, F1** (0132 order: a STREAM_STATUS push from the safety tick after a CH394 reset,
before the session ends). The cleared fw head stays at 6e592b53 until F1 is fixed or fw-m4 shows
it cannot happen. 6e2488be clears once the fix is reviewed.

Open: F1; the spec range 7f13ee4f..ab24d9bf (T-A3-81, 0145) is not yet reviewed; HIS-21 is a
priority for the radio.

## Addendum: spec/draft 7f13ee4f..c3ffe6ce

openg7250 asked for 415d532d..c3ffe6ce. The cleared spec head is 7f13ee4f (review 163), and
415d532d is the first commit after it, so the gate read 7f13ee4f..c3ffe6ce. That covers 415d532d
as well. 7f13ee4f is an ancestor of c3ffe6ce. There are six commits, all by on8st, with no merges,
in 6 files (+217 -26).

- **415d532d, c3ffe6ce:** the r1.0 PR checklist (editorial): the TX lock audit's docs commit on
  fw/v2-m1, and the counts after T-A3-81 (607 ids).
- **b7b86d0f, 96e2fd4a (0145, proposed, then accepted as (c) with N = 5 ms):**
  - Keyed beside a DUC stream, at a rate up to ddc0_keyed_max, DDC0 takes a slot ahead of port
    1029 only while the DUC FIFO holds at least 5 ms and within 0141's 2 ms read bound.
  - A DDC0 loss while it waits is unintended (byte 30 bit [0], rx_lost).
  - B10.7 items 1 and 2 change, T-B10-55 gains a second half, T-B10-56 gets a reading note, and
    T-B10-58 is new.
  - The context is emu's run on fw 3e99a61f, at about 1.74 ms per DUC packet against one every
    1.25 ms. It is labelled as the image's cost, not as a HIS fact.
  - "This clock" and "a faster clock (P-NET-1)" refer to the firmware's own clock choice and the
    spec's P-NET-1 parameter. No core or crystal frequency is named.
- **0b7de805:** Annex X1 D35 and the release notes for 0145. These are host-facing behaviour
  only.
- **ab24d9bf:** T-A3-81, A3.10 under a DUC stream on the emulator keying build.
  - The keyed timeout must act within B10.5's tolerance, and an SWR UNKEY and REDUCE within
    10 ms of the injected sample.
  - The sensor words are simulated values per Annex P.
  - This is the test that fw 6e2488be answers.

Checks:

- **Token scan** (.work/clean-room/r166/spec.diff): two hits, "CH394" in 0145's context (the
  chip drops the rest, gap_1029) and "SPI" in T-A3-81's row. Both are terms the spec already
  uses.
- **Commit messages:** no hits.
- No pin, no register map, and no stock sequence, timing or value.
- **Safety (0023, 0025):** not touched. 0145 lets DDC0 take a slot only while the DUC FIFO holds
  at least 5 ms, so it cannot cause a DUC underflow, and the TX limits are untouched.

Verdict: spec/draft c3ffe6ce **CLEARED**, no findings.

## Addendum: fw/v2-m4 6e2488be..2a89969e (the F1 fix and 0145)

6e2488be is an ancestor of 2a89969e. There are three commits, all by on8st:

- 12881f30, the merge of spec/draft c3ffe6ce;
- 6dd44fe2;
- 2a89969e.

**12881f30, the merge.**

- The spec it brings in is the range cleared above.
- `git diff c3ffe6ce 2a89969e -- product/spec` is empty.
- The remerge diff shows no conflict resolution.
- It changes only spec, so it has no full-line log of its own. That is acceptable.

**2a89969e, the fix for F1.**

- P2::end_if_link_down holds the guard from 73a5ed6f: on a down link, a running session ends
  through session.end_on_link_down, with its events. It is now the first statement of P2::cnc
  (after its short-packet discard) and of P2::tick_key.
- tick_limits always runs after tick_key, both in read_hp_drained and at the pass's tick sites.
  So after a CH394 reset the safety tick ends the session before tick_key or tick_limits sends
  any push.
- The first 1027 read of a check comes before the safety tick, and it goes through cnc's same
  guard.
- Layout guards:
  - end_on_link_down has one caller, end_if_link_down;
  - end_if_link_down is called in exactly two places, cnc and tick_key;
  - tick_key starts with it;
  - tick_key and tick_limits are called equally often.
- Host test (stop_bound.rs): after a reset with the safety tick due, the session ends and nothing
  goes to the owner. The same rig without the guard shows F1's STREAM_STATUS push, so the test
  can fail.
- The unkey and the dropped arm come from the session end on the link loss (B5.8). That is the
  same end the session tick would have made one step later.
- **F1 is closed.**

**6dd44fe2, 0145 (c) and T-B10-58.**

- In read_hp_drained, after a 1029 read and its 1027 check, P2::keyed_slot_ok allows one DDC0
  packet. All of these must hold:
  - keyed beside a DUC stream;
  - DDC0 running, so at or below ddc0_keyed_max and not in the keyed pause;
  - a DDC0 packet's worth of samples waiting;
  - the DUC FIFO holding at least 5 ms of samples (ddc::KEYED_SLOT_DUC_MARGIN_MS, 960 samples at
    192 a millisecond).
- The existing compile-time assertion bounds one packet plus a High Priority read, a datagram and
  four checks below the 2 ms read bound.
- This is spec 0145 as cleared above.
- The slot sends from the ring. It writes no FPGA 0x01 frame (those still wait for the safe
  state, 0144; HIS 80). No HIS 80 or HIS 85 fact is touched.

Checks:

- **Token scan** (.work/clean-room/r166/m4b.diff): CH394 ×8, in comments and the test, already
  used in fw. The commit messages hit CH394 ×1. No pin, no register value, no stock behaviour.
- **Safety (0023, 0025):** not touched. The TX lock is unchanged.
- **Full line,** repo g7250-fw-m4, files .work/logs/rgate-test-6dd44fe2.log and
  rgate-test-2a89969e.log. Each shows test result: ok ×285, FAILED 0, FULL-LINE-OK,
  rgate: ended DONE code 0, and an ==COMMIT== line and rgate-job line that match the commit.

Verdict: fw/v2-m4 6e2488be and 2a89969e (code part) **CLEARED**, and F1 is closed. The cleared
fw/v2-m4 head is now 2a89969e. The image set at 2a89969e follows as an addendum.

## Addendum: image set 2a89969e

One run of build.sh --repro with the three emulator-only images, at 2a89969e (rustc 1.100.1).

- **Sums:** shasum -a 256 -c passes in both the shared images folder and fw-m4's:
  - 2a89969e-repro: SHA256SUMS 24 of 24;
  - 2a89969e-emu-keys, -emu-ddc0 and -emu-keys-ddc0: EMU-SHA256SUMS 8 of 8 each.

  The sums files in the two copies are byte for byte the same.
- **Given hashes:** all 27 hashes in openg7250's message are in the sums files and in the logs
  (repo g7250-fw-m4, files .work/logs/build-2a89969e-set.log and
  .work/logs/rgate-image-2a89969e-set.raw).
- **Per log:**
  - "no test text" ×18;
  - "out/ holds exactly what SHA256SUMS lists" ×1;
  - "is refused as a product image" ×6;
  - "marked a test image and refused for a first install" ×3;
  - DONE code 0 in the .raw.

  The only warnings are the known embassy-stm32 max_value deprecation, ×11.
- **BUILD.txt:**
  - Every set reads revision 2a89969e9d and rustc 1.100.1.
  - -repro has build_prf3 none.
  - -emu-keys has emu_keys_build true and build_prf3 mode1.
  - -emu-ddc0 has emu_ddc0_build true and build_prf3 none.
  - -emu-keys-ddc0 has both markers, ddc0_keyed_max 48 and build_prf3 mode1.
- **Sharing:** the only file the emulator images share with the release set is g7250-boot.elf
  (2eb4309c…). The same file appears in all four sets.

Images 2a89969e ×4: CLEARED for the count. Images are named by image id only.

Review 166 is complete. Cleared heads: fw/v2-m4 2a89969e (code and images), spec/draft
c3ffe6ce. Open: nothing.
