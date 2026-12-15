# HIS gate review 160: tb/v1.1 ab249d67..993ec3f0, fw/v2-m4 5b5af363..482c09c9, spec/draft 4358a9a0..8c97c592

Date: 2026-12-15. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Ranges and gaps

| Range | Start cleared in | Commits | Merges | Files | On origin |
|---|---|---|---|---|---|
| tb/v1.1 ab249d67..993ec3f0 | review 158 | 1 | 0 | 2 (+227 -19) | 993ec3f0 |
| fw/v2-m4 5b5af363..482c09c9 | review 149 | 4 | 0 | 10 new (+390 -25) | 482c09c9 |
| spec/draft 4358a9a0..8c97c592 | review 159 | 1 | 0 | 5 (+122 -4) | 8c97c592 |

In every range the start is an ancestor of the end, and all commits are by on8st.

fw/v2-m4 builds on 1c2f46b2, the m3 head cleared in review 155. So `git log 5b5af363..482c09c9
^1c2f46b2` gives the three new commits 9e9b3b7f, a1f9bd32 and 482c09c9. The diff reviewed is
1c2f46b2..482c09c9.

## spec 8c97c592: decision 0143, accepted (a)

- A DUC stream starts with the owner's first DUC I&Q packet that arrives at port 1029 while that
  I&Q feeds the DUC. A packet has arrived when the firmware reads it or finds it held in the
  socket. A check of the socket's received size is enough ([CH394]).
- The stream ends 25 ms after the last such packet. It ends at once when B10.7 item 3 applies or
  the owner changes. B2.3 items 1 and 2 then hold unchanged: the 1 ms figure and the 2 ms bound.
- A host SHOULD keep its High Priority packets 10 ms apart until 25 ms after its last DUC packet.
- The decision is applied to B2.3, B10.7, Annex X1 D35, a new row T-B5-26, the checklist and
  traceability.
- Checks:
  - The 25 ms is the spec's own figure, the depth of B10.7's "DUC FIFO while unkeyed". It sets no
    stock behaviour.
  - [CH394] is the public datasheet. The spec already cites it 27 times, and HIS 40 clears the
    CH394's socket behaviour. The text names no register name or address.
  - Safety under 0023 and 0025: none touched. The change concerns High Priority timing only.

## fw 9e9b3b7f, a1f9bd32, 482c09c9 (P1 to P3)

- **P1, 9e9b3b7f:** a host model of the net loop in tests/read_bounds.rs. It uses step times from
  emu's T-B10-55 run of our own image 1c2f46b2-emu-keys-ddc0 (tick 1913 µs, management 3692 µs).
  The load line gains the net loop's own per-second figures (passes_ps, checks_ps, ddc0_slots_ps,
  ddc0_sent_ps, tick_us_ps, mgmt_us_ps, duc_iq_us_ps). They are not in GET_STATS.
- **P2, a1f9bd32:** while DDC0 is first, the DDC0 slot follows every check of 1027 and 1029 that
  leaves a packet waiting. Beside a DUC stream, unkeyed, a slot sends up to four packets
  (DDC0_PER_SLOT_BESIDE_DUC). A const assert keeps four packets plus a read inside
  READ_BOUND_BESIDE_DUC_US 10 000 (spec 4358a9a0, review 159). Otherwise one packet.
- **P3, 482c09c9:** the tick's sends (P2::tick_sends) become a stretch of their own, with a check
  before and after them. There are two new step maxima, step_ticksnd_us and step_mghandle_us.
  layout/tests/forbidden.rs pins the new order.
- Checks:
  - Every figure is fw's own, or a measurement of our image on the emulator. The SPI time
    constants (PACKET_SPI_US and the rest) are unchanged since review 149.
  - The DRDY interrupt's share appears only as an emulator measurement in a test comment. No new
    pin, register or address appears, and no stock sequence or timing.
  - Safety under 0023 and 0025: the four-packet slot applies only while not transmitting
    (`!self.transmitting()`). Keyed, 1029 keeps its 2 ms and goes first. No keying path changes.
- Full lines, each in repo g7250-fw-m4, file .work/logs/rgate-test-<id>.log:

  | Commit | test result: ok | FAILED | FULL-LINE-OK | rgate: ended DONE code 0 | ==COMMIT== and rgate-job id |
  |---|---|---|---|---|---|
  | 9e9b3b7f | 285 | 0 | yes | yes | match |
  | a1f9bd32 | 285 | 0 | yes | yes | match |
  | 482c09c9 | 285 | 0 | yes | yes | match |

## tb 993ec3f0: T-B10-55 over the whole session, count floors, 1027 burst check

- T-B10-55 judges DDC0 loss before the key and after the resume, not only while keyed. Each part
  needs no skip and at least count_floor packets: rate / 238 per second, less 10 % and 100 ms.
- third_after_2ms: two High Priority packets back to back and a third 2 ms later, judged by
  hp_rx +3. It is placed with net.inject and time.wait, with no keepalive during the burst.
  Without those fixtures on an emulator, it is information only.
- T-B10-56 and T-B10-57 (unkeyed_judged) take the same count floor.
- Checks:
  - Bench-interface terms only: fixture names and fields, hp_rx, gap_1029, ports 1027 and 1029,
    and 238 samples per DDC0 packet, which is [P2]'s public figure.
  - net.inject (host, from_port, to_port, at_us, payloads) and time.wait match the cleared
    FIXTURES at emu/bench eaf2e287. tb already uses them in t_b5_more.py and t_cw.py.
  - No spec import in the range. openg7250 reports units 1443 OK on the clean extract.

## Token scan

- tb: no hits in the diff or the commit message.
- fw: three hits on the word "register" (the status-register and register-packet pushes, P2
  terms). No hits in the commit messages.
- spec: the [CH394] socket received-size citation (see above). No hits in the commit message.

## Observation (product side, not a gate finding)

fw's `ddc::DUC_STREAM_HOLD_MS` is 100. In 482c09c9 it is fw's own placeholder, "ours until spec's
rule for the end of a DUC stream". Decision 0143, in the same review, sets that end at 25 ms. So
from 25 to 100 ms after the last DUC packet, fw still sends four-packet slots, where 0143 has 1027
back on its 2 ms bound. T-B5-26 tests exactly that window. This is a conformance item for fw-m4,
not a hardware or clean-room matter.

## Verdict

CLEARED per range, no findings:

- tb/v1.1 993ec3f0
- fw/v2-m4 482c09c9
- spec/draft 8c97c592

The cleared heads are now tb/v1.1 993ec3f0, fw/v2-m4 482c09c9 and spec/draft 8c97c592. Open: the
product-side observation on DUC_STREAM_HOLD_MS, for fw-m4. The gate holds after this review, as
ON8ST asked.
