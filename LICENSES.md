# Licences

Everything in this repository is licensed under the **MIT licence**; the text is in
[LICENSE](LICENSE). Decided by ON8ST on 2026-12-24 (PLAN 41; decision 0151 in
`product/spec/decisions/`, which supersedes 0018 for this repository).

The repository's notice, in `LICENSE`, is "Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and
ON8ST". The holder of each part is in the table below; a part's own notice names its holder.

| Component | Licence | Holder | Notice |
|---|---|---|---|
| `re/analysis/` | MIT | Joeri Van Dooren (Guru-RF) | `LICENSE` |
| `re/emu/` | MIT | ON8ST | `re/emu/LICENSE` |
| `his/` | MIT | ON8ST | `LICENSE` |
| `product/spec/` | MIT | ON8ST | `product/spec/LICENSE.md` |
| `product/firmware/` | MIT | ON8ST | `LICENSE`; `product/firmware/DEPENDENCIES.md` |
| `product/tools/g7250ctl/` | MIT | ON8ST | `LICENSE`; `product/tools/g7250ctl/DEPENDENCIES.md` |
| `product/refmodel/`, `testbench/` | MIT | ON8ST | `LICENSE` |
| Root documents, `tools/`, `.github/`, `website/` | MIT | ON8ST | `LICENSE` |

Third-party code and material keep their own licence:

- `product/firmware/board/vendor/embassy-stm32-0.6.0/`: `MIT OR Apache-2.0`, with its own
  `LICENSE-MIT` and `LICENSE-APACHE`.
- The crates the firmware and g7250ctl link, each under the licence its `Cargo.toml` declares,
  listed in the component's `DEPENDENCIES.md`.
- Material quoted in the spec (the openHPSDR protocol documents, the TCI documentation, the WCH
  CH394 datasheet, the Xiegu G7250 manual): its owners' terms; see `product/spec/sources.md`.

The G7250 backend contributed to AetherSDR lives in AetherSDR, not here, and is GPL-3.0 as
AetherSDR is (decision 0151).
