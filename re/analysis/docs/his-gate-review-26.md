# HIS gate review 26 — clean-room check of fw/v2-m1 7ceae91b..fb569f9d

Asked by openg7250 on 2026-12-09. The question: does the range carry any
hardware fact beyond the cleared HIS at his/next 8de5214c?

The range has five commits and no merges: 866f0f1d, 9bc05a8d, d3d8433c,
fb9d0925 and fb569f9d. All five have the on8st noreply address as author and
committer. The diff is in `.work/clean-room/r26/range.diff` (15 files, +699
−70).

| Commit | What it states | Source | Result |
| --- | --- | --- | --- |
| 866f0f1d saturating time | every `Instant` difference saturates (`since`); the A3.6b pin sample at every flash poll, also after the give-up | embassy-time; our own A3.6b (0066); the RM0468 flash and IWDG facts already in review 24 | ours |
| 9bc05a8d timekeep tests | replays of emu's late erase: TIM12 counts 19296 and 23908, CYCCNT 926923504, 512000264 cycles | emulator run T-A1-85 on 3f4508ed (our product image in our model), the 8 s limit and 64 MHz HSI ours | test fixtures, emulator data |
| d3d8433c late-interrupt patch | gp16 time driver: the counter's half read with the flags, 2 or 3 half periods counted by parity | our change to vendored embassy-stm32; general-purpose timer UIF, CC1IF, CNT (RM0468) | MCU and ours |
| fb9d0925 begin by the same rule | `timekeep::begin` counts pending half periods with `g7250_late` | ours | ours |
| fb569f9d CH394 send-wait | `udp_close` refuses while SEND has not ended (SendUnderWay); INT_TIMEOUT counts a lost datagram; SEND_END_MS 2.5 s then the MODE bit 7 software reset instead of a CLOSE; set-up again after it; socket 7 borrow gated (TakeGate) | HIS 40 8de5214c (F2-Q6, MODE bit 7 §7.1.1); 2.5 s, the 200 ms wait and the 10 probes ours | HIS and ours |

- No commit names a board pin, a board part beyond the CH394 of HIS 40, an
  address of the radio's FPGA or RF parts, or anything the factory firmware
  does.
- `soft_reset` states that after the reset the socket buffers are back at
  2 KiB each. That is a public part fact (CH394DS1 V1.2, register table p8,
  Sn_RXBUF_SIZE and Sn_TXBUF_SIZE reset value 0x02), already used by the
  driver since its W5500-based start, and the code sets the buffers again
  anyway. Not stock, not a leak.
- fb569f9d follows HIS 40 at 8de5214c: no CLOSE or re-open before
  INT_SEND_SUC or INT_TIMEOUT (re-open closes first through `udp_close`),
  INT_TIMEOUT counted as lost, and past the firmware's own bound the software
  reset, never a CLOSE. The reset duration is not in the HIS, and the code
  says so: the 200 ms and the version-register probes are its own choice.
- SEND_END_MS = 2.5 s lies above the 1.8 to 2.0 s of HIS 40 only with RTIME
  and RCN at their defaults. The firmware writes neither (checked in
  fb569f9d: `common::RTR` and `common::RCR` are defined, never written).

## Nits

- **N1:** `crates/radio/src/dhcp_client.rs`, the comments on SEND_END_MS and
  TakeGate cite "emu's HIS entry his/next-ch394send 34af54b7, not cleared
  yet" and "pending clearance", and say "up to 8 repeats". HIS 40 is cleared
  at 8de5214c: cite that, and write "up to RCN = 8 repeats (HIGH; 8 or 9
  open)", as HIS 40 does.
- **N2:** the 2.5 s margin depends on RTIME and RCN staying at their
  defaults. A note at SEND_END_MS, or a forbidden.rs check that RTR and RCR
  are never written, would keep that true if a later change sets them.

Safety, seen while reading and not asked. The new waits and the chip reset
touch only the CH394 over SPI6 and its sockets. No RF pin, flash or supply
path is in them, and the A3.6b samples now go on after the flash give-up.

**fw/v2-m1 7ceae91b..fb569f9d: CLEARED**, with nits N1 and N2. It has no
hardware fact beyond HIS 8de5214c and public part documents, and no stock
behaviour.
