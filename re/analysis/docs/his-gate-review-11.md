# HIS gate review 11 — emu CH394 model against CH394DS1 (emu/bench 398f93d)

Scope: nine points of the emu CH394 model (`re/emu/models/csharp/G7250Ch394.cs`,
`re/emu/docs/CH394-model.md` at emu/bench 398f93d), checked against the CH394
datasheet.

Document judged against: **CH394DS1, "CH394 手册 1", 版本 1.2** (PDF title
"CH394DS1 V1.2", created 2025-06-19, 45 pages, page footers "V1.2"). Source:
the LCSC distributor copy named by the coordinator
(atta.szlcsc.com, file 9EC0C6F644C6D345895781592F6A1E96.pdf, SHA-256
49722bca0b87a548e51f574252e8cd5b9c406486961648f389f53d314725aa49). The
official wch.cn download page returns only a JavaScript shell, with no PDF
link. The PDF is kept in `.work/ch394/` (excluded) and is not tracked.
The manual covers the CH394Q (SPI). The CH394L is in CH394DS2, which I did
not check.

Naming: the CH394 manual does not use W5500 register names. VERSIONR is
**CHIPV**, Sn_SR is **Sn_STA**, Sn_MR is **Sn_MODE**, Sn_CR is **Sn_CTRL**,
IR is **GINT**, CONFLICT is **IP_CONFLI**. The addresses match: 0x0039,
socket 0x0003, socket 0x0000, socket 0x0001 and 0x0015.

## Verdict per point

1. **VERSIONR reads 0x04: not stated.** Table 6-1 (p. 8) lists 0x0039
   CHIPV, RO, reset value "0xXX". §7.1.16 (p. 14) says only "该寄存器用于获取芯片版本"
   ("this register gives the chip version"). No value is given, so 0x04
   stays a HYPOTHESIS.
2. **MACRAW on socket 0 only: confirmed.** "注：只有 Socket 0 可以使用 MACRAW 模式。"
   ("only Socket 0 can use MACRAW mode"). This appears in table 7-8 (§7.2.1,
   p. 15), table 7-11 (§7.2.4, p. 17), table 8-5 (p. 24) and §12.2.7
   (p. 41).
3. **Sn_SR 0x42 in MACRAW: confirmed.** Table 7-9, OPEN (p. 16):
   "0100（MACRAW） 0x42（MACRAW）". Table 7-11 (p. 17): "42H MACRAW".
4. **TX frame from the destination MAC on, without FCS, no padding: not
   stated.** §12.2.7 (p. 41) says only
   "在 MACRAW 模式下，CH394Q 会透明传输以太网和单片机之间的数据，不会对数据进行 TCP/IP 封装"
   ("in MACRAW mode the CH394Q passes data transparently between Ethernet
   and the MCU, with no TCP/IP encapsulation"). The manual does not say where
   the frame starts, whether the chip adds the FCS, or whether it pads short
   frames.
5. **RX frame behind a 2-byte big-endian length.**
   - The 2-byte header is **confirmed**. §12.2.7 (p. 41):
     "CH394Q 会在接收到数据的头部添加 2 个字节的信息表。" ("the CH394Q adds a 2-byte
     information table at the head of the received data"). The layout is
     "数据包长度 2 Byte | 数据 N Byte" (packet length 2 bytes, then the data, N
     bytes).
   - Byte order is **not stated for the buffer**. §7.1 (p. 10) says big-endian
     for the registers only.
   - Whether the length counts the 2 header bytes is **not stated**. The
     layout gives only the field name "数据包长度" next to "N Byte". The UDP
     header (§12.2.4, p. 39) uses the same name for its 2-byte length field.
     That suggests the frame alone, but it is an inference, not a datasheet
     fact. Both stay HYPOTHESIS, as the model has them.
6. **Sn_MR bits in MACRAW** (table 7-8, §7.2.1, p. 15; same text in table
   8-5, pp. 23–24):
   - **bit 7 MFEN: contradicted (multicast).** The datasheet text is:
     "打开 MAC 地址过滤后，Socket n 只会接收网络上目的 MAC 为 CH394Q 自身 MAC 地址以及广播地址的包"
     ("with MAC filtering on, Socket n receives only frames whose
     destination MAC is the CH394Q's own MAC address or the broadcast
     address"). Multicast is not in the pass list. The model lets multicast
     through under MFEN unless MMB is set.
   - **bit 6 BCASTB: confirmed.** "该位置 1 后，在 UDP 和 MACRAW 模式下，Socket n 将不接收网络上的广播包"
     ("when set, in UDP and MACRAW mode Socket n does not receive
     broadcasts").
   - **bit 5 MMB: contradicted (condition).** The datasheet text is
     "当 Socket n 工作在 MACRAW 模式时 … 1：屏蔽组播包。该位置 1 后，在 MACRAW 模式下，Socket n 将不接收网络上的组播包"
     ("in MACRAW mode … 1: block multicast; when set, Socket n does not
     receive multicast"). It has no MFEN condition. The model applies MMB
     only while MFEN is set (W5500 behaviour).
   - **bit 4 MIP6B: confirmed** (named UCASTB_MIP6B).
     "该位置 1 后，在 MACRAW 模式下，Socket n 将不接收网络上的 IPv6 包" ("when set, in
     MACRAW mode Socket n does not receive IPv6 frames").
7. **The chip does no ARP of its own in UDP mode: contradicted.**
   - Table 7-9, command 21H (printed "SNED_MAC", p. 16):
     "该命令只有在 Socket n 为 UDP 模式时生效。发送流程与 SEND 命令相同，但发包前不通过 ARP 获取对端 MAC 地址，直接采用 Sn_DMAC 所设 MAC 地址发送"
     ("valid only in UDP mode; the same as SEND, but without getting the
     peer MAC by ARP first; sends to the MAC set in Sn_DMAC"). So SEND in
     UDP mode does resolve the peer by ARP.
   - Supporting text:
     - §7.2.6 Sn_DMAC (p. 18): "ARP 成功后，该寄存器存放了 Socket n ARP 过程中得到的 MAC 地址".
     - §7.2.3 Sn_INT bit 3 INT_TIMEOUT (p. 17): "当 Socket n ARP 超时 … 产生此中断".
     - §7.1.11 RTIME (p. 13), which also times ARP retransmission.
     - §7.1.1 MODE bit 1 FARP (pp. 10–11): "开启强制 ARP 后，每包 UDP 报文发送前会强制发送 ARP 请求".
   - The manual does not say how the chip answers ARP requests for its own
     IP.
8. **IR bit 7 CONFLICT: partly stated.**
   - §7.1.7 GINT, table 7-2 (p. 11), bit 7 IP_CONFLI, RW1Z:
     "当 CH394Q 检测到自身 IP 地址和同一网段内的其他网络设备 IP 地址相同时会产生此中断"
     ("raised when the CH394Q detects that another device on the same subnet
     uses its own IP address").
   - Writing 1 clears it: **confirmed** (RW1Z, p. 10 legend: "写 1 清除此位").
   - Its enable is GINTE bit 7 (§7.1.8, p. 12).
   - Which frames trigger it, in which socket modes, and whether it needs the
     link are **not stated**. The model's trigger (an ARP frame carrying the
     chip's non-zero SIPR, link up) is not contradicted, but it stays an
     emulator assumption.
   - In IPv6 mode a separate GINT bit 2 IP_CONFLI_V6 (DAD on the LLA, 1 s)
     exists (table 8-3, p. 23). The model is IPv4 only.
9. **Socket buffer sizes that are not a power of two: mapping not stated.**
   - §7.2.12 and §7.2.13 (p. 19): Sn_RXBUF_SIZE and Sn_TXBUF_SIZE take
     "0 到 16，对应 0 到 16KB" (0 to 16 KB), in 1024-byte blocks ("每个块的长度为 1024 字节").
     The blocks are reallocated in socket order 0 to 7, and the sum per
     direction must not exceed 16 KB.
   - §6.2 (p. 9) gives 16K RX and 16K TX.
   - How a 16-bit Sn_TX_WR or Sn_RX_RD pointer maps onto a size that is not a
     power of two is not stated. So "pointer mod size" stays an emulator
     assumption. The model's "0–16 KiB in whole KiB" is **confirmed**.
   - Wording note for `CH394-model.md`: the datasheet says 16 KiB per
     direction (§6.2, §7.2.12–13). The 32K in the features list (p. 2,
     "内置 32K RAM … 每个 Socket 收发缓冲区可以自由配置") is the total.

## Model fixes for emu

- **F1 (point 6, MFEN):** with MFEN set in MACRAW, drop multicast. Pass only
  the chip's own MAC and broadcast (`G7250Ch394.cs:559`).
- **F2 (point 6, MMB):** in MACRAW, MMB drops multicast whether MFEN is set
  or not (`G7250Ch394.cs:560`).
- **F3 (point 7):** in UDP mode the chip does ARP of its own:
  - SEND (20H) resolves the peer MAC by ARP;
  - ARP failure gives Sn_INT bit 3 (TIMEOUT);
  - SEND_MAC (21H) sends to Sn_DMAC without ARP;
  - FARP (MODE bit 1) forces an ARP request before each UDP packet.

  If emu keeps this unmodelled, the model doc must say "not modelled", not
  "the chip does no ARP". Model it, or at least log it as unmodelled. Either
  way, drop the claim.
- Points 1, 4, 5 (byte order and length), 8 (trigger) and 9 (mapping) stay
  HYPOTHESIS or emulator assumptions. The model doc should cite CH394DS1 V1.2
  with the sections above. Points 2 and 3 and the confirmed parts of 5, 6, 8
  and 9 may move from HYPOTHESIS (W5500) to VERIFIED (CH394DS1 V1.2).

## Gate note

All of this is datasheet behaviour of the part. No stock-firmware behaviour
is involved, so it may pass to the product side once it is in his/.

## Verdict

**CHANGES** for the emu model: F1, F2 and F3. Confirmed: 2, 3, the 2-byte
header of 5, BCASTB and MIP6B of 6, the RW1Z clear of 8, and the block sizes
of 9. Not stated: 1, 4, the byte order and length meaning of 5, the trigger
of 8, and the pointer mapping of 9.

## Final check — emu/bench d6fc0e1 and 00c372f (on 1ce84ae)

Scope: (1) d6fc0e1, the MACRAW filter (`G7250Ch394.cs:567-575`), and (3)
00c372f, F3 way A: the header comment, `NoteArp`, `CH394-model.md`, the
run-level note in `testlist_run.py` and `PRODUCT-RUNNER.md`. a9b754a (eth.frame,
T-EMU-43) is out of scope. Judged against CH394DS1 V1.2, as above.

**(1) Filter, against table 7-8 (p. 15): OK.**
- Each drop matches the datasheet:
  - BCASTB drops broadcast;
  - MMB drops multicast with no MFEN condition (F2);
  - MFEN drops every frame that is neither the chip's own MAC nor broadcast,
    so multicast too (F1);
  - MIP6B drops IPv6.
- The order: table 7-8 gives none. Each test only drops, so the set of
  dropped frames does not depend on the order. The order chooses only the
  reason that is logged, and the doc states it as the model's choice. OK.
- "With no filter bit set, every frame is taken" is named as an emulator
  assumption. OK.
- Small point, no change needed: IPv6 is recognised by EtherType 0x86DD at
  offset 12, so a VLAN-tagged IPv6 frame is not caught. The datasheet says
  only "IPv6 包".

**(3) F3 and the doc: one wording fix (C1); everything else OK.**
- The "not stated" points of review 11 are all kept as named emulator
  assumptions, not as facts:
  - CHIPV 0x04;
  - the TX frame start, FCS and padding;
  - the RX length's byte order and whether it counts the header;
  - the CONFLICT trigger;
  - the pointer mapping for sizes that are not a power of two.

  The confirmed points that moved to VERIFIED are each cited correctly:
  - MACRAW on socket 0 only;
  - Sn_STA 0x42;
  - the 2-byte header;
  - the four filter bits;
  - IP_CONFLI RW1Z and GINTE bit 7;
  - 1 KiB blocks, 16 KiB per direction, and the 32 KiB total.

  The register-name mapping is correct.
- The F3 text, checked against pp. 10–18, is accurate on these points:
  - SEND in UDP mode resolves the peer by ARP, read from the SEND_MAC
    definition (table 7-9, p. 16);
  - Sn_DMAC holds the ARP result (§7.2.6, p. 18);
  - an ARP timeout sets Sn_INT bit 3 (§7.2.3, p. 17);
  - FARP is MODE bit 1, with an ARP request before each UDP packet
    (§7.1.1, pp. 10–11).

  The model's warnings and the run-level note say the same, and "the chip
  does no ARP" is withdrawn.
- **C1 (`CH394-model.md`, "Not modelled"):** "RTIME and RCOUNT time the
  retries (§7.1.11 p. 13)" is not accurate.
  - §7.1.11 RTIME (p. 13) gives the retransmission time for TCP and for ARP.
  - The retry count is **RCN** (§7.1.12, p. 13; RCNT in table 6-1, p. 7),
    not RCOUNT. §7.1.12 does not name ARP.

  Suggested wording: "RTIME times the ARP retries (§7.1.11 p. 13); the retry
  count RCN (§7.1.12) does not name ARP". The header comment and the
  run-level note do not have this error.

**Final check verdict: CHANGES (C1 only).** (1) is CLEARED at d6fc0e1. (3) is
CLEARED at 00c372f apart from C1, a one-line doc fix. C1 needs only a diff
check.

Side remarks for HIS (his session, not part of this verdict). CH394DS1 V1.2
answers or corrects these his/40 items:
- **RST# low time:** at least 1 µs (tRSTTEMP0). Power-on reset to host
  access takes 27–35 ms (tRSTTEMP3). Both are in §10.4.3, table 10-6, p. 36.
- **The 62 MHz feature:** it is on p. 2 (chapter 2, "特点", the features
  list), not chapter 1.
- **MAC (F2-Q3):** "芯片出厂时已经烧录了由 IEEE 分配的 MAC 地址" (the chip leaves the
  factory with an IEEE-assigned MAC address), §7.1.4, p. 11.
- **PHY_CFG at 0x002E (§7.1.15, pp. 13–14):** the bits are RST 7, OPWD 6,
  OPMDC 5:3, DUPS 2, SPDS 1 and LINKS 0. That is the W5500 layout, so it can
  move from MEDIUM to VERIFIED.
- **UDP receive header (F2-Q5):** §12.2.4 (p. 39) gives 8 bytes: IP 4, port
  2, length 2. No destination address is reported.
- **"W5500-register-compatible, per its datasheet":** CH394DS1 V1.2 never
  names the W5500. The compatibility rests on the matching map, not on a
  datasheet statement.

## C1 diff check — emu/bench b2dcae5 (on 00c372f)

`git diff 00c372f b2dcae5`: `re/emu/docs/CH394-model.md` only, 3 lines in and
2 out. The new text says RTIME is the TCP and ARP retransmission time
(§7.1.11, p. 13), and that the retry count register RCN (§7.1.12; RCNT in
table 6-1) does not name ARP. Both match CH394DS1 V1.2, and nothing else
changes.

**CLEARED** at b2dcae5. Review 11 is closed: F1 to F3 and C1 are done.
