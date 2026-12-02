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

- Package: `ccusage` (pinned version in `packaging/ccusage-version.txt`, currently
  `20.1.2`), fetched from the upstream `@ccusage/ccusage-*` npm packages
  (`https://www.npmjs.com/package/ccusage`)
- License: MIT (`https://github.com/ryoppippi/ccusage/blob/main/LICENSE`)
- Copyright (c) 2025 ryoppippi
- Compiled into a standalone native executable with `bun build --compile`, which embeds
  the `ccusage` package, its transitive npm dependencies, and the Bun runtime.
- Bun runtime notices: Bun itself is MIT-licensed and statically links
  JavaScriptCore/WebKit (LGPL-2.0) along with other third-party libraries (MIT, BSD,
  Apache-2.0, and similar permissive licenses). See Bun's license documentation
  (`https://bun.com/docs/project/license` and
  `https://github.com/oven-sh/bun/blob/main/LICENSE.md`) for full details and WebKit
  relinking instructions.

```text
MIT License

Copyright (c) 2025 ryoppippi

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```
