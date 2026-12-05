# 0113 — The bench's I&Q feed while a test holds PTT on the radio

- Status: accepted (ON8ST, 2026-12-05, "accept every proposed decision as the answer sheet recommends", relayed by the openg7250 session); proposed 2026-12-01. From the answer sheet item 49
  (`analysis/on-answer-sheet.md`), on a backlog request relayed by the openg7250 session.
- Date: 2026-12-01
- Builds on: 0105 (measurement build, proposed), B10.5 (TX IQ underrun), A3.9a item 6 ("RF
  commanded" and the "RF while not keyed" check), `analysis/measurement-protocols.md` 0.2.
- Question for ON8ST: in the keyed stage of a radio day, does each test that holds PTT without I&Q
  of its own declare the feed it gets (zero, quiet or its own), with the declared feed logged in
  its result (yes = (c))? T-A3-08 was added to the quiet tests on 2026-12-02, after 0113 went on
  the list.

## Context

On the radio the bench sends no I&Q that a test did not ask for. A PTT key with no samples then
ends in the TX IQ underrun of B10.5 (unkey reason 3), so a test that only holds PTT cannot judge
what it is for. The two feeds that keep the key do different things:
- **zero** (every I and Q 0): the key holds, but no RF is commanded (A3.9a item 6), so the "RF
  while not keyed" check runs inside the transmission after `t_blank`, and only the carrier
  leakage of P-SEN-3 reaches the load;
- **quiet** (a small constant non-zero sample, as the reference model's I = +64): RF is
  commanded, so the SWR, forward-power and fault tests see a transmission to judge.

openg7250's provisional rule of 2026-12-01, zero for every test, is withdrawn: zero broke
T-A3-02, T-A3-14 and T-A3-24, which need RF commanded. So nothing is in force. tb's bench already
declares a feed per test: quiet for the SWR and fault tests, and zero where a test judges "RF not
commanded".

## Decision (proposed default, (c))

1. In the keyed stage of a radio day only (the measurement build of 0105, its cap, dummy loads and
   the wattmeter confirmed; protocols 0.2), a test that holds PTT without I&Q of its own declares
   its feed, and the bench feeds it:
   - **quiet**: a small constant non-zero sample, the value tb's bench uses (I = +64, as the
     reference model), for the tests that judge a transmission with RF commanded;
   - **zero**: every sample 0, for the tests that judge "RF not commanded";
   - **its own**: the test's samples, as the CW carrier of protocols 2.3 and 6.2.
2. Each result names the feed it ran with. A test with no declaration does not run in the keyed
   stage.
3. Outside the keyed stage nothing is fed and nothing keys (protocols 0.2; the bench rules of 0105
   item 6).

## Alternatives considered

- (a) Zero for every such test. It is simple, but it breaks the tests that need RF commanded
  (T-A3-02, -14, -24): the radio sees no transmission to limit.
- (b) Quiet for every such test. Then the "RF while not keyed" case inside a key (A3.9a item 6)
  can never be judged on the radio.

## Cost

- The bench: one declaration per keyed test. tb's declared feed already exists.
- No firmware change; the radio's behaviour is the spec's, whatever the bench feeds.

## Consequences

- No spec text. `analysis/measurement-protocols.md` 0.2 already states (c) as proposed.
- Tests: the keyed stage's radio runs of T-A3-02, T-A3-14, T-A3-24 and T-A3-08 (quiet; T-A3-08 holds
  PTT with no I&Q of its own and would otherwise underrun; added 2026-12-02, before acceptance, as
  tb declares it), and the tests judging "RF while not keyed" inside a key, T-A3-22 and T-A3-57
  (zero). The feed is a bench input, so no
  test row changes.

## Sources

- Spec B10.5, A3.9a item 6, Table A3-2; decision 0105 (proposed); `analysis/measurement-protocols.md`
  0.2; `analysis/on-answer-sheet.md` item 49; tb's declared feed, as relayed by openg7250.
