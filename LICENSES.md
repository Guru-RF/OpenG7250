# Licences

Everything in this repository, except the third-party material listed below, is licensed under
the **MIT licence**; the text is in
[LICENSE](LICENSE). Decided by ON8ST on 2026-12-24 (PLAN 41; decision 0151 in
`product/spec/decisions/`, which supersedes 0018 for this repository).

The repository's notice, in `LICENSE`, is "Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and
ON8ST". Joeri Van Dooren (Guru-RF) and ON8ST hold every part together, and each part's own notice
reads the same (ON8ST, 2026-12-25), except `re/analysis/`, held per part as the table shows, and
the third-party material listed below.

| Component | Licence | Holder | Notice |
|---|---|---|---|
| `re/analysis/`: the RE material moved in on 2026-11-19, except `re/analysis/firmware/` | MIT | Joeri Van Dooren (Guru-RF) | `re/analysis/LICENSE` |
| `re/analysis/`: the documents written since (the gate reviews and the other analysis documents) | MIT | ON8ST | `re/analysis/LICENSE` |
| `re/emu/` | MIT | Joeri Van Dooren (Guru-RF) and ON8ST | `re/emu/LICENSE` |
| `his/` | MIT | Joeri Van Dooren (Guru-RF) and ON8ST | `LICENSE` |
| `product/spec/` | MIT | Joeri Van Dooren (Guru-RF) and ON8ST | `product/spec/LICENSE.md` |
| `product/firmware/` | MIT | Joeri Van Dooren (Guru-RF) and ON8ST | `LICENSE`; `product/firmware/DEPENDENCIES.md` |
| `product/tools/g7250ctl/` | MIT | Joeri Van Dooren (Guru-RF) and ON8ST | `product/tools/g7250ctl/LICENSE` (the tool's own, shipped at the top of its package; ctl/mit-m4 4bb0cd62, gate review 356); `product/tools/g7250ctl/DEPENDENCIES.md` |
| `product/refmodel/`, `testbench/` | MIT | Joeri Van Dooren (Guru-RF) and ON8ST | `LICENSE` |
| Root documents, `tools/`, `.github/`, `website/` | MIT | Joeri Van Dooren (Guru-RF) and ON8ST | `LICENSE` |

Third-party code and material keep their own licence; MIT does not cover them:

- `re/analysis/firmware/`: Xiegu's own files (the stock firmware release and its Main and
  Control unit images, Xiegu's update guide and CI-V reference, its ExtIO driver and rig file, its
  release note and readme): Xiegu's material, under Xiegu's terms. This project grants no right
  to them (decision 0024 R7). They stay where they are, the owner's choice (ON8ST, 2026-12-24), made knowingly against 0024
  R7 for that folder (ON8ST, 2026-12-25).
- `product/firmware/board/vendor/embassy-stm32-0.6.0/`: `MIT OR Apache-2.0`, with its own
  `LICENSE-MIT` and `LICENSE-APACHE`.
- The crates the firmware and g7250ctl link, each under the licence its `Cargo.toml` declares,
  listed in the component's `DEPENDENCIES.md`.
- Material quoted in the spec (the openHPSDR protocol documents, the TCI documentation, the WCH
  CH394 datasheet, the Xiegu G7250 manual): its owners' terms; see `product/spec/sources.md`.

The G7250 backend contributed to AetherSDR lives in AetherSDR, not here, and is GPL-3.0 as
AetherSDR is (decision 0151).
