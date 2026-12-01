# Third-Party Notices

This distribution bundles `agburn`, its compiled Rust crate dependencies (including
bundled SQLite), and a standalone compiled `ccusage` executable.

## agburn

- License: MIT
- Copyright (c) 2026 Eduard Dudar
- See `LICENSE` in this distribution.

## Compiled Rust Dependencies

The `agburn` binary statically compiles the direct and transitive Rust crates pinned in
`Cargo.lock`.

### Direct crates

- `chrono` 0.4.45 (`MIT OR Apache-2.0`)
- `rusqlite` 0.43.0 (`MIT`), built with `bundled` SQLite via `libsqlite3-sys` 0.40.0 (`MIT`)
  - Bundled SQLite C source: Public Domain (`https://www.sqlite.org/copyright.html`)
- `serde_json` 1.0.154 (`MIT OR Apache-2.0`)

### Transitive crates (by SPDX license expression)

- `MIT`: `libsqlite3-sys`, `slab`, `zmij`
- `MIT OR Apache-2.0` / `Apache-2.0 OR MIT` / `MIT/Apache-2.0`:
  `android_system_properties`, `autocfg`, `bitflags`, `bumpalo`, `cc`, `cfg-if`,
  `core-foundation-sys`, `fallible-iterator`, `fallible-streaming-iterator`,
  `find-msvc-tools`, `futures-core`, `futures-task`, `futures-util`, `iana-time-zone`,
  `iana-time-zone-haiku`, `itoa`, `js-sys`, `libc`, `log`, `num-traits`,
  `pin-project-lite`, `pkg-config`, `proc-macro2`, `quote`, `rustversion`, `serde`,
  `serde_core`, `serde_derive`, `shlex`, `smallvec`, `syn`, `vcpkg`, `wasm-bindgen`,
  `wasm-bindgen-macro`, `wasm-bindgen-macro-support`, `wasm-bindgen-shared`,
  `windows-core`, `windows-implement`, `windows-interface`, `windows-link`,
  `windows-result`, `windows-strings`
- `Unlicense OR MIT`: `memchr`
- `(MIT OR Apache-2.0) AND Unicode-3.0`: `unicode-ident`

## Bundled ccusage Executable

- Package: `ccusage` (pinned version in `packaging/ccusage-version.txt`, currently `20.1.2`)
- License: MIT (`https://github.com/ryoppippi/ccusage/blob/main/LICENSE`)
- Compiled into a standalone native executable with `bun build --compile`, which embeds
  the `ccusage` package, its transitive npm dependencies, and the Bun runtime.
