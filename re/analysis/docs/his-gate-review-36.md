# HIS gate review 36 — emu's answers to fw-m4's 21 DDC0 questions (for 0134 (a))

Asked by openg7250 on 2026-12-10, before the text goes to the product side.
The text is `.work/emu-answers-ddc0-fw-m4.md` (105 lines, emu/bench
3d17b074). The question: does any answer carry a hardware fact beyond
his/next 27a96e7a? The areas named are bus latching, the 0x01 rate index,
the DRDY rate and the 0x04 sample format.

The text says it gives bench-interface terms: "what the emulator's FPGA
model accepts and does. This is not hardware behaviour ... a build must not
rely on anything below that HIS 80 calls unknown." That framing is right.

The gate checked each answer against HIS 80 at 27a96e7a
(`.work/clean-room/his80-27a96e7a.md`). Most answers are model behaviour,
clearly marked, or restate HIS 80 with its tags. Six places do not: they go
beyond HIS 80, cite it wrongly, or present a model choice as if it held on
the radio.

## Lines to change before the text goes out

| # | Answer | Text | Problem | Change |
| --- | --- | --- | --- | --- |
| L1 | A.1 | "**Yes, as the spec reads HIS 80.** … A byte is latched on STB's rising edge … The falling edge does nothing." | HIS 80 gives the polarity only (active-high, MEDIUM) and says "the FPGA's sampling edge is not documented". The rising-edge latch is the model's choice, not HIS 80's. | "The model latches on STB's rising edge and ignores the falling edge (the model's choice; HIS 80 gives the polarity, MEDIUM, and leaves the FPGA's sampling edge undocumented). On the radio, keep D0–D7 and CMD stable for the whole high phase of STB, until it is low again." |
| L2 | A.3 | the model keeps the read byte on D0–D7 "until the next read strobe", readable whenever the pins are inputs | HIS 80: the MCU samples D0–D7 during STB's high phase (MEDIUM), and when the FPGA releases them is not known. A build that reads after STB falls would pass here and might fail on the radio. | Add: "On the radio, sample D0–D7 while STB is high (HIS 80); the model's longer hold must not be relied on." |
| L3 | B.5 | "the rate index, byte 23 **bits 0-1**" | HIS 80 says only "byte 23 most likely the rate index (MEDIUM)". The bit field is in neither HIS nor spec. If it comes from the RE (the factory image's frame), it is a stock data format: **it goes to the HIS first**, through emu's HIS change and the gate, with its tag. If it is the model's own choice, say so. | Either a HIS 80 change ("byte 23 bits 0–1 the rate index", tag and basis), or "the model reads the rate index from byte 23 bits 0–1 (the model's choice; HIS 80: byte 23 most likely the rate index, MEDIUM; the bit field is not known)". |
| L4 | B.8 and the summary | "I then Q always" and "What fw can rely on in the model: … 0x04 bytes I then Q" | HIS 80: "Which of the two values is I and which is Q is **not known**." It is fine as the model's order, but "rely on" in the summary invites a build to depend on it. | B.8: "I then Q (the model's order; HIS 80: which is I is not known)". Summary: "… 0x04 bytes as two 24-bit values per sample, the model's first taken as I (on the radio, not known: HIS 80 F4-Q4) …". |
| L5 | C.10 | "DRDY pulses from power-on, with or without a frame" | Not in HIS 80, and nothing on the radio says it. It is a model choice presented as plain behaviour. | "(the model's choice; when the FPGA starts DRDY is not known)". |
| L6 | C.11 | "Big-endian is the model's choice, HIS 80 **HYPOTHESIS**" | Mis-cited. HIS 80 F4-Q4 gives big-endian, three bytes per value, MSB first, as **MEDIUM**. | "HIS 80 MEDIUM". |

## Answers that pass as written

- **A.2:** no timing modelled; HIS 80 F4-Q1 keeps the timing open.
- **A.4:** 0x05, 0x06, 0x09 and 0x0A are counted and logged, which matches
  HIS 80's MUST NOT. A read with no command returns 0 in the model.
- **B.5 apart from L3, B.6, B.7 and B.9:** model behaviour. The NCO words at
  offsets 1, 5 and 19 are as in HIS 80. Bytes 0 and 9–18 are ignored, and
  HIS 80 leaves them unknown. The frame of up to 64 bytes is the model's
  tolerance; HIS 80's frame is 24 bytes.
- **C.10 apart from L5:** about 48 kHz and a rising edge on PE10 are HIS
  80's values (MEDIUM). Rate-independent is consistent with 8/4/2/1 samples
  per DRDY.
- **C.12:** counter mode at 384 kS/s, +8 per DRDY at rate index 0, follows
  from HIS 80's rate table.
- **C.13:** the newest block is marked as the model's choice (HYPOTHESIS),
  with HIS 80 F4-Q6 cited as not known.
- **D.14–D.20:** these are fixtures. The CH394 SEND is cited correctly
  (HIS 40 F2-Q6). D.17's 20.8 µs follows from about 48 kHz. D.18's one-bit
  EXTI pending is HIS 80 F4-Q7 (VERIFIED).
- **E.21:** no timing figure is given, which is right. The 5629 ns bound is
  the spec's.

No answer gives a factory timing, value or sequence. The only possible
stock content is L3's bit field, and that is why it goes to the HIS first
if it comes from the RE.

**Not passed as is. Change L1 to L6, with L3 through the HIS first if it is
RE-derived. Then it can go to the product side; a diff check of the edited
text is enough.**

## emu's own request, the same text

On 2026-12-10 openg7250-emu asked for the same review. Its file
`re/emu/.private/to-fw/emu-answers-ddc0-fw-m4.md` is byte-for-byte the text
reviewed above (`diff` against `.work/clean-room/r36/`). The findings L1 to
L6 stand. Answers to emu's four points:

1. **Clean-room:** L1 to L6 above. One correction to emu's note: the
   big-endian sample order is HIS 80 MEDIUM, not "HYPOTHESIS where HIS 80
   says not known" (L6). The newest block after a late read is rightly the
   model's choice, with F4-Q6 not known.
2. **Names:**
   - PE8–PE10, D0–D7, STB, CMD and DRDY are HIS 80's names. INT# is HIS 40's
     (PC13). Port 1035 is the spec's DDC0 port. All fine.
   - TX_FSR is not in HIS 40. It is the W5500 name of a public datasheet
     register, so it is not an RE fact. For fw, who reads HIS 40 and
     CH394DS1, write it as the CH394's Sn_TX_FS (0x0020, CH394DS1 V1.2 §7.2,
     p19). That is nit **L7**.
3. **D.18:** the wording is right. HIS 80 F4-Q7 has the EXTI pending
   register as one bit per line (VERIFIED). Renode's latch is the model, and
   "not yet checked with DDC0" is stated.
4. **E.21:** the reason is about the emulator alone (fixed instruction rate,
   no pipeline, no wait states, no interrupt-entry cost). It makes no claim
   about the chip. It passes.

**Not cleared as is: L1 to L6, and nit L7. A diff check of the edited text
is enough.**

## Diff check of the edited answers (v1 to v2)

Emu's edited file, copied to `.work/clean-room/r36/emu-answers-v2.md`, was
diffed against the reviewed version. Every changed line is one of L1 to L7,
and nothing else changed.

- **L1:** polarity cited as HIS 80 MEDIUM; the rising edge marked as the
  model's choice; "on the radio, keep D0–D7 and CMD stable for STB's whole
  high phase".
- **L2:** "on the radio, sample D0–D7 while STB is high (HIS 80); the
  model's longer hold must not be relied on".
- **L3:** bits 0–1 of byte 23 are marked as the model's choice, with HIS
  80's "byte 23 most likely the rate index (MEDIUM)" quoted. Emu states the
  choice is not from the RE.
- **L4:** "the first value as I is the model's choice: HIS 80 says which is
  I is not known". The summary now names the model's choices, and says a
  build must not carry them to the radio.
- **L5:** DRDY from power-on is marked as the model's choice.
- **L6:** big-endian is cited as HIS 80, MEDIUM.
- **L7:** the CH394's Sn_TX_FS, 0x0020, CH394DS1 §7.2, p19.

**emu-answers-ddc0-fw-m4.md v2: CLEARED** for fw-m4.
