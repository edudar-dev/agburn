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
- `crossterm` 0.29.0 (`MIT`)
- `rusqlite` 0.43.0 (`MIT`), built with `bundled` SQLite via `libsqlite3-sys` 0.40.0 (`MIT`)
  - Bundled SQLite C source: Public Domain (`https://www.sqlite.org/copyright.html`)
- `serde_json` 1.0.154 (`MIT OR Apache-2.0`)
- `unicode-width` 0.2.3 (`MIT OR Apache-2.0`)
- `zstd` 0.14.6 (`BSD-3-Clause`), with `zstd-safe` 8.5.0 (`BSD-3-Clause`) and `zstd-sys`
  2.2.1 (`BSD-3-Clause AND BSD-2-Clause`)
  - Crate and bundled Zstandard 1.6.0 C source licenses are reproduced below

### Transitive crates (by SPDX license expression)

- `MIT`: `crossterm_winapi`, `libsqlite3-sys`, `mio`, `redox_syscall`, `slab`, `zmij`
- `MIT OR Apache-2.0` / `Apache-2.0 OR MIT` / `MIT/Apache-2.0` / `Apache-2.0/MIT`:
  `android_system_properties`, `autocfg`, `bitflags`, `bumpalo`, `cc`, `cfg-if`,
  `core-foundation-sys`, `document-features`, `errno`, `fallible-iterator`,
  `fallible-streaming-iterator`,
  `find-msvc-tools`, `futures-core`, `futures-task`, `futures-util`, `getrandom`,
  `iana-time-zone`, `iana-time-zone-haiku`, `itoa`, `jobserver`, `js-sys`, `libc`, `litrs`,
  `lock_api`, `log`, `num-traits`, `parking_lot`, `parking_lot_core`, `pin-project-lite`,
  `pkg-config`, `proc-macro2`, `quote`, `rustversion`, `scopeguard`, `serde`,
  `serde_core`, `serde_derive`, `shlex`, `signal-hook`, `signal-hook-mio`,
  `signal-hook-registry`, `smallvec`, `syn`, `vcpkg`, `wasm-bindgen`,
  `wasm-bindgen-macro`, `wasm-bindgen-macro-support`, `wasm-bindgen-shared`,
  `winapi`, `winapi-i686-pc-windows-gnu`, `winapi-x86_64-pc-windows-gnu`,
  `windows-core`, `windows-implement`, `windows-interface`, `windows-link`,
  `windows-result`, `windows-strings`, `windows-sys`, `windows-targets`,
  `windows_aarch64_gnullvm`, `windows_aarch64_msvc`, `windows_i686_gnu`,
  `windows_i686_gnullvm`, `windows_i686_msvc`, `windows_x86_64_gnu`,
  `windows_x86_64_gnullvm`, `windows_x86_64_msvc`
- `Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT`: `linux-raw-sys`, `rustix`, `wasi`
- `MIT OR Apache-2.0 OR LGPL-2.1-or-later`: `r-efi`
- `Unlicense OR MIT`: `memchr`
- `(MIT OR Apache-2.0) AND Unicode-3.0`: `unicode-ident`

## Zstandard Licenses

The `zstd`, `zstd-safe` and `zstd-sys` crates:

```text
BSD 3-Clause License

Copyright (c) 2026, Alexandre Bury

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are met:

1. Redistributions of source code must retain the above copyright notice, this
   list of conditions and the following disclaimer.

2. Redistributions in binary form must reproduce the above copyright notice,
   this list of conditions and the following disclaimer in the documentation
   and/or other materials provided with the distribution.

3. Neither the name of the copyright holder nor the names of its
   contributors may be used to endorse or promote products derived from
   this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```

The bundled Zstandard C source:

```text
BSD License

For Zstandard software

Copyright (c) Meta Platforms, Inc. and affiliates. All rights reserved.

Redistribution and use in source and binary forms, with or without modification,
are permitted provided that the following conditions are met:

 * Redistributions of source code must retain the above copyright notice, this
   list of conditions and the following disclaimer.

 * Redistributions in binary form must reproduce the above copyright notice,
   this list of conditions and the following disclaimer in the documentation
   and/or other materials provided with the distribution.

 * Neither the name Facebook, nor Meta, nor the names of its contributors may
   be used to endorse or promote products derived from this software without
   specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND
ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE FOR
ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
(INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON
ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
(INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```

## Bundled ccusage Executable

- Package: `ccusage` (pinned version in `packaging/ccusage-version.txt`, currently
  `20.1.4`), fetched from the upstream `@ccusage/ccusage-*` npm packages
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
