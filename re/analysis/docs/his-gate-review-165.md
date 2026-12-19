# HIS gate review 165: fw/v2-m4 9411d66f..9e0edb2e (code part)

Date: 2026-12-19. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.
The images for 9e0edb2e will follow as an addendum to this doc.

## Range and gaps

| Range | Start cleared in | Commits | Merges | Files | On origin |
|---|---|---|---|---|---|
| fw/v2-m4 9411d66f..9e0edb2e | review 164 | 4 | 0 | 9 (+365 -72) | 9e0edb2e |

9411d66f is an ancestor of 9e0edb2e, and all four commits are by on8st. The range does not touch
product/spec. The spec text used below is the cleared spec/draft 7f13ee4f.

## The commits

- **0f14efd2:** P2::ddc0_slot now calls chip.complete() inside its timed span. Because of this,
  step_slot_us includes the wait for the last packet's send. The read_bounds Board model adds a
  packing time per packet and a CPU share for the DRDY service, and there is a new test.
- **91d6d624:** the keyed pause (0142, reason 15).
  - The pause is now started from the tick as soon as the stream status reads reason 15.
  - Ddc0::pass_max stops the DRDY reader at the pause's first pass and starts it again at the
    first pass after the pause.
  - pause_ended skips once. The skip covers the samples discarded plus the samples of the time the
    reader was off at the rate in force, and is at least one. There is no byte 30 bit [0] and no
    rx_lost, as B11.7 and T-B10-55 require.
  - An overflow before the first pass is still a loss.
  - The ddc0_path tests now have a DRDY clock at ddc::DRDY_HZ, which was already in fw at
    9411d66f.
- **dd58187b:** the tick is split into three stretches, each followed by a check of 1027 and 1029:
  - P2::tick (the session part);
  - P2::tick_key (the keyed timeout, the TX time, the hang delay and the relays);
  - P2::tick_limits (the DUC's take, the silence check and the start of t_blank, then the limits
    and sensors, the underrun, the TX state, the stream status and the keyed pause's drain).

  Both new parts run after the tick's sends, at both tick sites. Two step indices are added
  (15, 16).
- **9e0edb2e:** the DUC datagram's SPI read (step 5) and its handling (step 17) are timed apart.
  The keyed status packet between entries gets step 18. STEPS is now 19, and the load line stays
  under 1400 bytes.

## Checks

- **Token scan** (.work/clean-room/r165), 10 diff hits: DMA, SPI, "16 MHz", Ch394 and HIS 80.
  - All of them are terms fw already used at 9411d66f, where they were cleared earlier: "16 MHz"
    is in net.rs's SPI6 note (P-NET-1, HIS 40), DMA and SPI appear more than 500 times, and
    HIS 80 is cited 93 times.
  - The new text uses them only for timing and for the network chip's send path. It contains no
    pin, no register value and no stock sequence.
- **Commit messages:** DMA ×3, MHz ×1, Ch394 ×1. These are the same cleared terms.
- **Figures:** the numbers in the code and messages come from emu's prove run on 3e99a61f and
  from the fw model: 0.73 ms per read, 1.74 ms per datagram, 47 % DRDY share, 1983 us tick, and
  hp_gap 2115 and 3333. They are emulator and firmware measurements, not HIS facts and not stock
  behaviour. The emulator's figures stay with emu, as cited in the messages.
- **Safety (0023, 0025):** no installation path, boot stage, option byte or EEPROM write is
  touched. The TX lock is unchanged. The key-path and limits code is split into two
  functions, and only two things are added: a push on change at the end of tick_key, and the start
  of the keyed pause from the stream status.
- **Full line,** repo g7250-fw-m4, files .work/logs/rgate-test-<id>.log for 0f14efd2, 91d6d624,
  dd58187b and 9e0edb2e. Each shows test result: ok ×285, FAILED 0, FULL-LINE-OK,
  rgate: ended DONE code 0, and an ==COMMIT== line and rgate-job line that match the commit.

## fw-m4's question: is a status packet that is one pass old within B10 and A3?

This question is about the product spec, not about the HIS. The order of the steps is
firmware's own design and uses no HIS or stock fact, so the gate has no finding on it. The final
answer belongs to spec and tb. The gate's reading of the cleared spec text:

- **A3 (Table A3-2):** each reaction time runs from the first measurement beyond the threshold
  until the action takes effect. The status report is not part of that time.
  - The actions still run in the same pass: the unkey and REDUCE in tick_limits, and the keyed
    timeout, TX time and relays in tick_key.
  - The change adds tick_sends and one or two read_hp calls before them within the pass. On
    average the interval between two checks is unchanged, but a single interval can grow by
    those reads.
  - Whether the times hold under any load (A3.10) is shown by T-A3-02 and the B10.5 tolerance
    tests on the emulator, not by this gate.
- **B9.4 and B8.4 ("immediately" = 5 ms):**
  - A change made in tick_key or tick_limits is pushed in the same stretch. When "changed" is
    set, sync_tx_state and update_stream_status run there, so the event bound depends on that
    push and not on the periodic packet.
  - While transmitting, status_keyed sends the 1 ms packets between the pass's entries, after
    tick_key. These carry the current state.
  - Only the periodic packet sent in tick_sends can lag, by at most one pass. B9.4 (0139) bounds
    the timing of the packets, not how old their content is.
  - If spec wants a bound on content age, that is a spec decision, not a gate decision.

## Verdict

CLEARED, no findings: fw/v2-m4 9e0edb2e (code part). The images will follow as an addendum.

Open: nothing.

## Addendum: image set 9e0edb2e

One run of build.sh --repro with the three emulator-only images, at 9e0edb2e (rustc 1.100.1).

- **Sums:** in both copies, the shared folder (/Users/Shared/work/og7250/g7250-fw/.work/images)
  and fw-m4's (.work/images), shasum -a 256 -c passes:
  - 9e0edb2e-repro: SHA256SUMS 24 of 24;
  - 9e0edb2e-emu-keys, -emu-ddc0 and -emu-keys-ddc0: EMU-SHA256SUMS 8 of 8 each.

  The sums files in the two copies are byte for byte the same.
- **Given hashes:** all 27 hashes in openg7250's message are in the sums files. Each is also in
  both logs: repo g7250-fw-m4, files .work/logs/build-9e0edb2e-set.log and
  .work/logs/rgate-image-9e0edb2e-set.raw.
- **Per log:**
  - "no test text" ×18;
  - "out/ holds exactly what SHA256SUMS lists" ×1;
  - "is refused as a product image" ×6;
  - "marked a test image and refused for a first install" ×3;
  - DONE code 0 in the .raw.

  The only warnings are the known embassy-stm32 max_value deprecation, ×11.
- **BUILD.txt:**
  - Every set reads revision 9e0edb2e69 and rustc 1.100.1.
  - -emu-keys has emu_keys_build true. -emu-ddc0 has emu_ddc0_build true and build_prf3 none.
  - -emu-keys-ddc0 has both markers, ddc0_keyed_max 48 and build_prf3 mode1, as at 3e99a61f.
- **Sharing:** the only file the emulator images share with the release set is g7250-boot.elf
  (6c7e9cbe…). The same file appears in all four sets.

Images 9e0edb2e ×4: CLEARED for the count. This doc names images by image id only.
