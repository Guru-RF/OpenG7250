# g7250ctl: dependencies and their licences

g7250ctl is GPL-3.0-or-later (decision 0026; LICENSES.md). Every crate in `Cargo.lock` is listed
here with the licence its `Cargo.toml` declares. Every one offers MIT or Apache-2.0, and both are
compatible with GPL-3.0-or-later; g7250ctl takes each under MIT. `tests/dependencies.rs` fails
when `Cargo.lock` holds a crate or version that is missing here, or a licence outside the
accepted set.

Sources: `cargo tree -e normal,build --format "{p} | {l}"` and `cargo tree -e dev` on
aarch64-apple-darwin. For the crates other platforms pull in (`r-efi`, `wasip2`, `wit-bindgen`,
`const-oid`), the licence comes from the crate's own `Cargo.toml`.

| Crate | Version | Licence | Used |
|---|---|---|---|
| g7250-proto | 0.1.0 | GPL-3.0-or-later | runtime; in this repository (product/firmware/crates/proto) |
| anstyle | 1.0.14 | MIT OR Apache-2.0 | runtime (clap) |
| block-buffer | 0.12.1 | MIT OR Apache-2.0 | runtime (digest) |
| cfg-if | 1.0.5 | MIT OR Apache-2.0 | runtime (getrandom, sha2) |
| clap | 4.6.9 | MIT OR Apache-2.0 | runtime |
| clap_builder | 4.6.7 | MIT OR Apache-2.0 | runtime (clap) |
| clap_derive | 4.6.9 | MIT OR Apache-2.0 | build (clap, proc-macro) |
| clap_lex | 1.1.2 | MIT OR Apache-2.0 | runtime (clap) |
| cmov | 0.5.4 | Apache-2.0 OR MIT | runtime (ctutils) |
| const-oid | 0.10.3 | Apache-2.0 OR MIT | optional (digest); not in this build |
| cpufeatures | 0.3.1 | MIT OR Apache-2.0 | runtime (sha2) |
| crypto-common | 0.2.2 | MIT OR Apache-2.0 | runtime (digest) |
| ctutils | 0.4.8 | Apache-2.0 OR MIT | runtime (digest) |
| digest | 0.11.3 | MIT OR Apache-2.0 | runtime (sha2, hmac) |
| getrandom | 0.3.4 | MIT OR Apache-2.0 | runtime (set-secret --generate) |
| heck | 0.5.0 | MIT OR Apache-2.0 | build (clap_derive) |
| hmac | 0.13.0 | MIT OR Apache-2.0 | runtime (g7250-proto); dev (tests) |
| hybrid-array | 0.4.15 | MIT OR Apache-2.0 | runtime (block-buffer, crypto-common) |
| libc | 0.2.191 | MIT OR Apache-2.0 | runtime, Unix (getrandom, cpufeatures) |
| proc-macro2 | 1.0.107 | MIT OR Apache-2.0 | build (clap_derive) |
| quote | 1.0.47 | MIT OR Apache-2.0 | build (clap_derive) |
| r-efi | 5.3.0 | MIT OR Apache-2.0 OR LGPL-2.1-or-later | runtime, UEFI only (getrandom) |
| sha2 | 0.11.1 | MIT OR Apache-2.0 | runtime (g7250-proto); dev (tests) |
| syn | 3.0.10 | MIT OR Apache-2.0 | build (clap_derive) |
| typenum | 1.20.1 | MIT OR Apache-2.0 | runtime (hybrid-array) |
| unicode-ident | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 | build (proc-macro2) |
| wasip2 | 1.0.4+wasi-0.2.12 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | runtime, WASI only (getrandom) |
| wit-bindgen | 0.57.1 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | runtime, WASI only (wasip2) |

## Open, for the owner

- `g7250-proto` declares GPL-3.0-or-later (`product/firmware/Cargo.toml`), while LICENSES.md says
  `product/firmware/` is "not yet set". Whichever licence the owner sets for the firmware, the
  protocol crate that g7250ctl links must allow GPL-3.0-or-later.
- `unicode-ident` adds Unicode-3.0 for its tables. It is used at build time only (by the macros
  that clap derives) and is not linked into the binary.
