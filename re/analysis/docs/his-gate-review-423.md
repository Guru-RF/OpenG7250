# HIS gate review 423: spec/draft cb7bf254..3a5b78cc

Verdict: **CLEARED**, no findings. As openg7250 asked, nothing in the new section is an RE fact beyond the cleared HIS.
Cleared spec/draft head: 3a5b78cc.

## Range
- cb7bf254 is an ancestor of origin/spec/draft 3a5b78cc. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+22 -1): analysis/release-notes-r1.0-draft.md (new section 4.6, and its status line).
- Saved in .work/clean-room/r423/.
- openg7250 reports ff, lint 0 of 609 and scan clean.

## Scans
- Diff token scan: "DAC", the product's own term (the drive DAC channel).
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Content
Section 4.6, "The emulator's test-method limits", says first that these are "how the test sees the firmware, not facts about the firmware or the radio", with no requirement change. Each point, checked against the clean-room rules:
- **The bench's keepalive delivery lag** (shifted bursts, 18.8 to 107 ms). This describes the bench, in bench terms. T-A3-81 (a) is judged from the radio's arrival (e7d50bef, my 419). T-B3-36 places its datagrams on the radio's clock (net.inject at_us), which is the same basis.
- **Pin events store-exact only on hooked ports, else a 50 µs sampler, order judged by seq only where store-exact.** This is a property of the emulator's tracing. It names no port, pin or register map, so it is a bench limit and not a hardware fact. The emulator's details stay on the RE side, as the role requires.
- **No traced RF-off write on the keying build's FPGA bus.** The FPGA write is a no-op in that build, so RF off is referenced to the drive DAC's 0, a lower bound, with the FPGA write 20 to 50 µs later in a release. That is a fact about our own firmware (fw-m4's code order, j4). It is not a hardware fact, and it uses only cleared terms (A3.9a item 1c, the drive DAC).
- **The net log's ring** (the first and last 100000 entries). A bench property.

None of these states a radio, FPGA or board fact beyond HIS 80, HIS 85 and the spec as cleared. The section warns a radio-day reader not to take these figures as the radio's.

**Clean-room.** Bench terms only. No stock behaviour, no RE fact.
