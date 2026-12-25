# HIS gate review 312: fw/v2-m4 52fd8237..9028cc17

Requested by openg7250 on 2026-12-25. One pushed commit on the product side (the firmware). It
makes four changes:
- the keyed interval beside a DUC stream now runs from the key sequence's first step (spec
  db509927, A3.9a item 4);
- a build check for the gate's 303 order question;
- 303 N1's wording in the TX lock audit;
- the optional 294 N1.

## Range checks
- 52fd8237, the cleared m4 head, is an ancestor of 9028cc17. origin/fw/v2-m4 is 9028cc17.
- There is one commit and no merges. Author and committer are on8st.
- 5 files changed, 81 lines in and 6 out: keypath.rs, p2.rs, cw_timer.rs, forbidden.rs and
  docs/tx-lock-audit.md.
- Saved for the record: .work/clean-room/r312/diff.txt and msgs.txt.

## Full line
rgate-test-9028cc17.log, run at the commit itself, shows:
- 325 "test result: ok", FAILED 0, FULL-LINE-OK 2;
- eleven ==RUN== and eleven CLIPPY-OK;
- "rgate: ended DONE code 0", and ==COMMIT== 9028cc17;
- slot A and slot B both 226956 bytes, unchanged.

## Clean-room scan
- The hits are cleared HIS 85 names: PC7, PF6, PH11, PF4, the chain A latch, and TIM7. They
  appear in the firmware's own pin tables (`TR_LINES`, `ALL_BACK`) and comments.
- There are no hits for "stock", "V1.0.1", "V2.0.1" or "factory".
- emu's figure, "25 packets lost in the first 44 ms", is our own image on the emulator.

## Content
- **The keyed interval.** The new `KeyPath::duc_iq_in_use_from_the_sequence` runs the same test
  as `duc_iq_in_use`: PTT, and not CW without break-in. It applies the test to
  `source.or(relay_wait).or(key_wait)`, so it holds from the key sequence's first step: through
  the relay settle and the key wait.
  - `P2::keyed_beside_duc` (and so `ddc0_first`, reason 15 and 1029 first) uses it.
  - `P2::duc_feeds` (the host's I&Q counted as feeding) uses it too.
  - `duc_iq_in_use` itself is unchanged for the underrun check and the crest factor. Those
    stay keyed-only.

  This is B10.7 item 1 after db509927. The host test covers:
  - a PTT sequence over several calls (holds through the sequence, and after the release
    neither form holds);
  - CW without break-in (no);
  - a CWX key (no).

  The three `fn_body` pins take the new form.
- **Safety.** This changes who has the bus and whether the FIFO counts the host's I&Q during
  the settle. It makes no permit, calls no `key`, and writes no drive, bias, T/R line or FPGA
  command. The drive is still written only past the key sequence's RF step (TX lock audit
  sections 2 and 3). Taking I&Q into the FIFO early is what B10.7 item 2's lead asks for.
- **303's order, the new build check
  `at_the_unkey_chain_a_is_written_after_the_three_t_r_lines_are_back_gate_303`.** In
  `BoardRf::unkey_step`, `safe::KeySequence.unkey_step(s)` (the pins back, plain GPIO writes)
  comes before chain A's single `spi1::shift_then(frame, chain_a_latch_pulse)`, and there is only
  one spi1 call in the step.
  - `ALL_BACK` holds the whole T/R step: the seven `TR_AND_RX_ATTENUATOR` entries.
  - `TR_AND_RX_ATTENUATOR` begins with all four `TR_LINES` (PF4, PF6, PC7, PH11).

  So chain A, bit 7 included, is written strictly after the three SEND candidates are back.
  That is the static half of what T-A3-76 judges on the rerun. **303's question is answered.**
- **303 N1.** The audit's 8076a607 row now reads "until PC7, PF6 and PH11 are back at their RX
  levels". **303 N1 is closed.**
- **294 N1, optional.** `cw_timer::sync` now has a `debug_assert!` that
  `SCB::vect_active() == ThreadMode`. It exists in debug builds only, so a release is unchanged.
  **294 N1 is closed.**

## Verdict
CLEARED, no findings. 303 N1 and 294 N1 are closed, and 303's order question is answered. The
cleared fw/v2-m4 head becomes 9028cc17.
