# HIS gate review 610: fw/v2-m4 ab14a0d7..61522506 (section compare for 607's condition)

Verdict: **CLEARED**, no findings, two notes.
- Cleared fw/v2-m4 head: 61522506.
- The radio hold carries over unchanged. The image code is not touched (flash +0).

## Range
- ab14a0d7 is an ancestor of origin/fw/v2-m4 61522506. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files: board/compare-sections.py (new, 175 lines), board/test_compare_sections.py (new, 152 lines), build.sh (+2). +329, nothing removed.
- Saved in .work/clean-room/r610/.

## Scans
- No message hits, stock and similar words 0, no asserts removed.
- The only token hit is a test's made-up revision string.

## Full line (fw-m4's log rgate-test-61522506, job mybnjgys)
- ==COMMIT== 615225069ca5.
- 325 ok, 0 FAILED, 12 CLIPPY-OK, FULL-LINE-OK twice, 13 ==RUN==. DONE code 0, after 13 min.
- Flash: A and B each 225940, +0.
- The poll and sleep check lines are present.
- **Host tests:** I ran test_compare_sections.py at 61522506 myself: 10 tests OK. Its output is not in the counted log (see N1).

## Content
- **compare-sections.py** takes ELF pairs and checks the following.
  - **Layout:** the allocated sections have the same names, types, addresses and sizes. .vector_table and .text are required.
  - **Bytes:** every allocated section with contents is byte-equal, except .image_header and .rodata. That includes .text, .vector_table and .data.
  - **.image_header:** a difference may only be:
    - the revision field (bytes 32 to 47), and only with a revision in both ELFs;
    - the CRC (bytes 12 to 15), which seals every other byte.
    - Anything else is "other".
  - **.rodata:** a difference region (gaps of up to 3 bytes merged) may only be:
    - a commit id: in each ELF, the whole hex run around the region equals that ELF's own header revision;
    - a panic-location line: one aligned word, under 10^6, in both ELFs, with a (pointer, length) beside it that names a ".rs" string.
    - Anything else is "other".
  - **Exit:** exit 1 on any "other", any layout change, or a missing required section.
- **It fails closed.** A region that runs into a non-hex byte, a revision length that does not match, or a word that is not a Location in both ELFs all fall to "other".
  - The Location test is liberal: either offset beside the word may hold the pointer, so a column word would also pass. That is accepted, because .text must be byte-equal. A code change that only altered a constant beside a Location, with .text unchanged, is not a realistic route.
- **Host tests** (10, on small ELFs built in the test):
  - pass: equal builds; commit id, CRC and line together, each classed;
  - fail: a .text byte, a .vector_table byte, another .rodata byte, hex text that is not the revision, a line word with no Location, another header byte, a resized section;
  - main's exit code is non-zero.
  - build.sh runs them under `set -eu`, so a failure stops the build.
- **The trial,** as reported: 7cb933ef against 08fa2302's emu-keys-ddc0 and emu-ddc0, A and B.
  - Equal: .vector_table (716), .text, .fault_text, .data and the pads.
  - Classed: one header commit id, one header CRC, one .rodata commit id.
  - These images carry no Location data, so the line class is only host-tested for now.
  - The negative case, 4ed22ca2 against 7cb933ef, exits 1.
- **This is the tool, not yet 607's condition met.** The condition is met when the tool runs on ab14a0d7's sets (A, B, emu-keys-ddc0) against 08fa2302's (see N2).

## Notes
- **N1: the tool's evidence into the counted log.** build.sh sends the host tests' stdout to /dev/null, and their summary ("Ran 10 tests ... OK") is not in rgate-test-61522506.
  - Please make the summary line, and at the set review the compare's own output (each pair's lines and "result: pass"), part of the counted log or the set's evidence folder.
  - This is the same kind of point as 603 N1.
- **N2: the condition's run.** Before any radio install of ab14a0d7, or of a later commit whose sets claim 08fa2302's DL1 group, give the compare run on that commit's sets against 08fa2302's sets: A, B and emu-keys-ddc0.
  - It must pass, with every difference classed.
  - If any later commit changes code, the compare fails, as it should, and the group runs on that commit's sets.

## Clean-room
- Our own build tool and tests.
- No hardware fact, stock behaviour, sequence or value. No emulator detail.
