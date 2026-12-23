# HIS gate review 281: emu/bench 1b206b80..b0d1b9ee

Requested by openg7250 on 2026-12-23. Six commits, pushed, RE side (the emulator).

## Range checks
- 1b206b80 (the cleared emu/bench head, review 256) is an ancestor of b0d1b9ee. The range has
  six commits and no merges. origin/emu/bench is b0d1b9ee. Author and committer are on8st.
- 11 files changed, 519 lines in and 10 out, all under re/emu: docs, the harness, the lane's
  mklist, the C# models, a baseline check and the fake bench. Nothing under his/ or product/.
- Saved for the record: .work/clean-room/r281/diff.txt and msgs.txt.

## The change
- **63eef8f9:** the endpoint's emulator.image, the fw image as text. G7250_EMULATOR_IMAGE as
  the run gives it (a count sets "fw/v2-m1 <8-char id>"), else BUILD.txt's revision and its
  build lines ("repro" with none), else not stated. Printable ASCII, 1 to 80 characters, or
  the run stops.
- **ed82657c:** flash.log's program_word, one entry per end of programming: t_us its own end,
  bank, sector, address, len 32, first_bus_event_us and fpga_bus_during from the word's first
  write to its end. The FPGA model hands each bus event (fall of low held, bus cycle, rise of
  driven) to the flash model through BusProbe, outside its lock. The run entries ("program")
  are unchanged: t_us the first word's end, t_last_us the last's, words.
- **b9a0c455:** G7250_IRQ_PROBE=<file>[,<from_us>,<to_us>], diagnostics only, off by default.
  Hooks at the vector entries of exceptions 56 and 70, a 1 ms sampler inside the window,
  100 ms buckets, and a 2 s ring dumped at a watchdog expiry (chained before the snapshot's
  hook) or on "irqprobe dump". A malformed value turns it off with a warning. Reads only.
- **d12affe7:** mklist --emu-build --uncounted lists a measurement build as a trial part. The
  list and result.json carry "uncounted": true. Without --uncounted a measurement build is
  refused as before. emu_build_check holds both and the runner's carry.
- **65190cd1:** program_word carries result, "ok" or "cut" for the word a power cut stops at.
- **b0d1b9ee:** the fake bench's T-EMU-27 takes the run entries, and checks the word's
  program_word entry apart.

## Do the entries match tb's reading (openg7250 asked; tb f148db07)
- **Run entries and words: yes.** t_flash.py's runs_without_words (from d7332394) takes
  op "program" without program_word, wants `words` word entries in [t_us, t_last_us] and,
  where both have one, inside the run's address range. ed82657c gives exactly that: each
  word's entry at its own end of programming, written before its run's entry, inside the
  run's span. bus_during(words=True) judges the erases and the word entries, never a run, so
  no word is judged twice. Every other tb reader of op "program" (t_stale, t_dhcp_keyed,
  t_setip, flash.py's check_flash, the counts in t_flash) asks for op "program" exactly and
  does not see program_word.
- **Cut entries: no. See F1.**

## Findings
- **F1 (65190cd1 against tb f148db07; not a leak, a mismatch in what tb reads).** At a
  planned cut during a program, the model now writes two entries with result "cut": the cut
  word's program_word (first), then the run's program entry (CloseProgram("cut"), with
  words_written and torn). tb's readers want one:
  - t_flash.py cut_entry (about line 924) takes the cut only if exactly one entry has result
    "cut", and it must be the op asked for. With two it returns None. So cut_at_word,
    cut_placed and the callers at about lines 1024, 1181, 1207 and 1295 find no cut.
  - The setup-cut check (about lines 1445 and 1454) wants exactly a program cut and then an
    erase cut. It now sees three entries, with program_word first, and records the case as
    missing.
  - The direction is safe: these become parts or misses, never passes. The any("cut")
    readers (about lines 1008, 1039 and 1314) are unchanged in effect. But every power-cut
    row in a count on this head would lose its result.
  - Fix on either side, as openg7250 decides. Either tb leaves is_word entries out of its
    cut readers, or emu gives the cut word something tb's cut readers do not take, such as
    keeping the run entry as the only result "cut" and putting the word's own state in
    another field. Both are bench terms. The fake bench did not catch it, because its
    T-EMU-27 runs no cut.
  - Until the fix, no power-cut row run on b0d1b9ee counts.

## Notes
- **N1 (ed82657c's stated limit).** The model only sees a word as in progress once its
  buffer address differs from the last word that ended. So a word programmed again at that
  same address has its bus events counted against no word, and its entry takes the state at
  its end as its start. For T-B5-22 that is a possible pass that saw nothing. Before
  T-B5-22's per-word result counts, emu should mark such a word in its entry (for example
  "start_seen": false), and tb should make it a part. The other way is to show that no such
  word occurs in the count's flash work.
- **N2 (the smoke).** The whole smoke at b0d1b9ee had no failure from these commits. The
  failures openg7250 lists are the known load cases, and all passed at 1b206b80 on a quieter
  host. That is enough for this review. The standing rule is a whole smoke after every
  emulator commit. So before results on this head count, I would like the failed checks
  (T-EMU-75, -85, -86, -38, -30, rcc_ccip, sock_diag and the self-check run) passed once on
  a normal host. That can be together with the F1 fix's smoke.
- **N3 (the probe's reach).** The IRQ probe's output (handler addresses, VTOR, EXTI pending
  lines 10 and 13, NVIC active bits, TIM6 CNT) is for fw-m4's T-B6-09 question.
  - The names are cleared: EXTI10 and DRDY on PE10 (HIS 80), CH394 INT# on PC13 (HIS 40),
    and TIM6 and the exception numbers (RM0468).
  - The handler addresses are the product image's own. Run on the product image, the probe's
    files may go to fw-m4 as they are.
  - A probe file from a stock image stays RE side, as review 230's N1 says for the snapshot.

## The four checks
- **Traceability:** the models read RM0468 and Arm registers (VTOR, NVIC IABR1, DWT CYCCNT,
  EXTI_CPUPR1, TIM6 CNT) and the main flash range. These are public MCU facts on the RE
  side. The bus probe uses HIS 80's CMD (PE8) and STB (PE9) state, already cleared in 256.
- **Tags:** none claimed.
- **Indirect leaks:**
  - **To tb:** only emulator.image (an image name and its build lines) and program_word's
    fields go to tb. These are flash addresses and sectors as the program entries already
    carry, result, and fpga_bus_during's cleared bench names. Both are bench terms only.
  - **Stock:** no stock, V1.0.1, V2.0.1 or factory text is in the diff or the messages.
- **Safety under 0023 and 0025:** emulator only. d12affe7 keeps a measurement build out of
  every count line, as 0109 says. The stock check passed at b9a0c455. The later commits
  change only flash.log entries, mklist and a fake-bench test, so no new stock run is needed.

## Scans
- **Token scan of the added lines:** EXTI, EXTI15_10, TIM6, the Arm and RM0468 addresses
  named above, gpioPortE, and the fake bench's own flash address 0x080E0120. All are public
  MCU names, cleared HIS names, or emulator internals under re/emu.
- **Commit-message scan:** TIM6, EXTI15_10 and EXTI pending bits 10 and 13, as above.

## Verdict
Clean room: CLEARED, no leaks. The cleared emu/bench head is now b0d1b9ee. One finding, F1,
holds for the count: program cut rows on this head do not count until tb or emu stops the
doubled "cut" entry. N1 must be settled before T-B5-22's per-word result counts. N2 asks for
the failed load checks to pass once on a normal host before the count.
