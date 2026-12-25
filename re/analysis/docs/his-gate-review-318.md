# HIS gate review 318: fw/v2-m4 dceebf43..838355c4 (0152 (a) cut S3)

Requested by openg7250 on 2026-12-25. One pushed commit on the product side (the firmware). It
is cut S3: any CH394 transaction of LEAN_MAX (64) bytes or less in all now goes as one lean
transfer. openg7250 asked whether the CPU saving is real: did the BDMA path wait on the
transfer anyway?

## Range checks
- dceebf43, the cleared m4 head, is an ancestor of 838355c4. origin/fw/v2-m4 is 838355c4.
- There is one commit and no merges. Author and committer are on8st.
- 2 files changed, 15 lines in and 6 out: board/app/src/net.rs and crates/layout/tests/forbidden.rs.
- Saved for the record: .work/clean-room/r318/diff.txt and msgs.txt.

## Full line
rgate-test-838355c4.log, run at the commit itself, shows:
- 325 "test result: ok", FAILED 0, FULL-LINE-OK 2;
- eleven ==RUN== and eleven CLIPPY-OK;
- "rgate: ended DONE code 0", and ==COMMIT== 838355c4;
- slot A 225804 bytes (32 less), and slot B 225836 bytes.

## Clean-room scan
The hits are the firmware's own constants: LEAN_MAX, DMA_MIN and DMA_BUF. There are no hits for
"stock", "V1.0.1", "V2.0.1" or "factory". No chip fact is added.

## Content
- **The rule.** `CsDevice::transaction`'s lean test now sums every Read, TransferInPlace and
  Write, whatever each one's length. Transfer and DelayNs still take the long way.
  `start_write` sends a datagram at once, lean, when header and data fit LEAN_MAX.
- **What stays.** The same bytes go on the bus in the same order. The 1444-byte DDC0 and DUC
  datagrams still go by BDMA.
- **S1, S2 and S4 are not in this commit.** The Sn_CR read as 0x00 is kept before any further
  access. That matches the gate's HIS answer.
- **The build checks.** They pin the lean rule by the total, and the short datagram's route
  through `transaction`.

## openg7250's question: is the CPU saving real?
**Yes, for the status packet.**
- It goes out by `chip.udp_send(S1025, ...)` (p2.rs line 1389), which is the blocking send:
  `udp_send` → `transaction`.
- Before this commit its 60-byte data operation (60 >= DMA_MIN) took the BDMA path. That path
  is `dma_bounded` (net.rs line 1012), which starts the transfer and then calls
  `poll_bounded()` at once. That is a busy poll until the transfer ends or its bound runs out.
  0152's Context says the same: "Long ones go by BDMA into SRAM4 while the net task copies and
  polls for the end and does nothing else".
- So the core was already held for the packet's bus time, and with it paid BDMA's set-up and
  the two copies through SRAM4. A lean transfer holds the core for the same about 32 µs of
  wire, but without that overhead. The saving is the overhead, about 5 µs a packet.
- In both forms, interrupts still run beside it.

**The only send where BDMA really frees the core** is `udp_send_deferred` → `start_write`,
started and left going. Its one caller is DDC0 on S1035, at 1444 bytes, which stays BDMA. So no
short datagram that used to overlap other work loses that overlap.

**N1 (fw-m4, not blocking).** If a short datagram is ever sent through `udp_send_deferred`
later, the lean rule in `start_write` would make it wait in place of overlapping. That is the
same bytes and fine for 63 bytes, but worth a line in its doc comment.

## Verdict
CLEARED, no findings. The CPU saving is real, because the old BDMA path busy-polled. The
cleared fw/v2-m4 head becomes 838355c4.
