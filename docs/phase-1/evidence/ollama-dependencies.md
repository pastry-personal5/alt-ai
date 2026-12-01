# Ollama dependency evidence

Status: Active

This snapshot records the versions, features, and declared licenses for the P1-M4 lockfile. The reference target is `aarch64-apple-darwin`.

`reqwest` 0.13.5 has no enabled crate features. Its HTTP/1 client uses `hyper` 1.13.0 and `hyper-util` 0.1.21. Tokio resolves with `net` in the production HTTP graph. The test graph also enables `test-util`. The dev-dependency explicitly requests both `net` and `test-util`.

The lockfile contains 143 dependency packages. Each declares a permissive license or a permissive alternative compatible with Apache-2.0. The Unicode-3.0 entries include ICU and related data and support crates, plus the Unicode component of `unicode-ident`'s combined license. Preserve the applicable license and copyright notices when redistributing dependencies.

Versions and license expressions come from [Cargo.lock](../../../Cargo.lock) and the resolved package manifests. The features column records the production and build graph on the reference target. A dash means the package is in the lockfile for a different target. `None` means Cargo reports no enabled features on the reference target. Cargo's dev graph differs only by the Tokio feature described above.

```sh
cargo metadata --locked --offline --format-version 1
cargo tree --locked --target aarch64-apple-darwin -e normal,build --format '{p}|{f}'
cargo tree --locked --target aarch64-apple-darwin -e normal,build,dev --format '{p}|{f}'
```

| Package | Version | Declared license | Reference build features |
|---|---|---|---|
| `ahash` | `0.8.15` | `MIT OR Apache-2.0` | default, getrandom, runtime-rng, serde, std |
| `aho-corasick` | `1.1.5` | `Unlicense OR MIT` | perf-literal, std |
| `allocator-api2` | `0.2.22` | `MIT OR Apache-2.0` | alloc |
| `atomic-waker` | `1.1.2` | `Apache-2.0 OR MIT` | None |
| `autocfg` | `1.5.1` | `Apache-2.0 OR MIT` | None |
| `base64` | `0.23.1` | `MIT OR Apache-2.0` | alloc, default, simd-unsafe, std |
| `bit-set` | `0.8.0` | `Apache-2.0 OR MIT` | std |
| `bit-vec` | `0.8.0` | `Apache-2.0 OR MIT` | std |
| `bitflags` | `2.13.2` | `MIT OR Apache-2.0` | None |
| `borrow-or-share` | `0.2.4` | `MIT-0` | alloc |
| `bumpalo` | `3.20.4` | `MIT OR Apache-2.0` | — |
| `bytecount` | `0.6.9` | `Apache-2.0/MIT` | runtime-dispatch-simd |
| `bytes` | `1.12.2` | `MIT` | default, std |
| `cfg-if` | `1.0.5` | `MIT OR Apache-2.0` | None |
| `data-encoding` | `2.11.1` | `MIT` | alloc, default, std |
| `displaydoc` | `0.2.7` | `MIT OR Apache-2.0` | None |
| `email_address` | `0.2.10` | `MIT OR Apache-2.0` | alloc, default, serde, serde_support, std |
| `equivalent` | `1.0.3` | `Apache-2.0 OR MIT` | None |
| `errno` | `0.3.15` | `MIT OR Apache-2.0` | default, std |
| `fancy-regex` | `0.18.0` | `MIT` | default, perf, std, unicode, variable-lookbehinds |
| `fluent-uri` | `0.4.1` | `MIT` | alloc, default, impl-error, serde, std |
| `foldhash` | `0.2.0` | `Zlib` | None |
| `form_urlencoded` | `1.2.3` | `MIT OR Apache-2.0` | alloc, std |
| `fraction` | `0.15.4` | `MIT OR Apache-2.0` | lazy_static, with-bigint |
| `futures-channel` | `0.3.34` | `MIT OR Apache-2.0` | alloc, default, std |
| `futures-core` | `0.3.34` | `MIT OR Apache-2.0` | alloc, default, std |
| `futures-task` | `0.3.34` | `MIT OR Apache-2.0` | alloc |
| `futures-util` | `0.3.34` | `MIT OR Apache-2.0` | alloc, slab |
| `getrandom` | `0.3.4` | `MIT OR Apache-2.0` | — |
| `getrandom` | `0.4.3` | `MIT OR Apache-2.0` | None |
| `hashbrown` | `0.16.1` | `MIT OR Apache-2.0` | allocator-api2, default, default-hasher, equivalent, inline-more, raw-entry |
| `http` | `1.5.0` | `MIT OR Apache-2.0` | default, std |
| `http-body` | `1.1.0` | `MIT` | None |
| `http-body-util` | `0.1.5` | `MIT` | default |
| `httparse` | `1.10.1` | `MIT OR Apache-2.0` | default, std |
| `hyper` | `1.13.0` | `MIT` | client, default, http1 |
| `hyper-util` | `0.1.21` | `MIT` | client, client-legacy, client-proxy, default, http1, tokio |
| `icu_collections` | `2.4.0` | `Unicode-3.0` | None |
| `icu_locale_core` | `2.4.0` | `Unicode-3.0` | zerovec |
| `icu_normalizer` | `2.4.0` | `Unicode-3.0` | compiled_data |
| `icu_normalizer_data` | `2.4.0` | `Unicode-3.0` | None |
| `icu_properties` | `2.4.0` | `Unicode-3.0` | compiled_data |
| `icu_properties_data` | `2.4.0` | `Unicode-3.0` | None |
| `icu_provider` | `2.4.0` | `Unicode-3.0` | baked |
| `idna` | `1.1.0` | `MIT OR Apache-2.0` | alloc, compiled_data, default, std |
| `idna_adapter` | `1.2.2` | `Apache-2.0 OR MIT` | compiled_data |
| `ipnet` | `2.12.3` | `MIT OR Apache-2.0` | alloc, default, std |
| `itoa` | `1.0.19` | `MIT OR Apache-2.0` | None |
| `js-sys` | `0.3.107` | `MIT OR Apache-2.0` | — |
| `jsonschema` | `0.46.10` | `MIT` | None |
| `jsonschema-regex` | `0.46.10` | `MIT` | None |
| `lazy_static` | `1.5.1` | `MIT OR Apache-2.0` | None |
| `libc` | `0.2.191` | `MIT OR Apache-2.0` | default, std |
| `litemap` | `0.8.3` | `Unicode-3.0` | None |
| `lock_api` | `0.4.14` | `MIT OR Apache-2.0` | atomic_usize, default |
| `log` | `0.4.35` | `MIT OR Apache-2.0` | None |
| `memchr` | `2.8.3` | `Unlicense OR MIT` | alloc, std |
| `micromap` | `0.3.0` | `MIT` | default |
| `mio` | `1.2.5` | `MIT` | net, os-ext, os-poll |
| `num` | `0.4.3` | `MIT OR Apache-2.0` | num-bigint, std |
| `num-bigint` | `0.4.8` | `MIT OR Apache-2.0` | std |
| `num-cmp` | `0.1.0` | `MIT/Apache-2.0` | None |
| `num-complex` | `0.4.6` | `MIT OR Apache-2.0` | std |
| `num-integer` | `0.1.47` | `MIT OR Apache-2.0` | i128, std |
| `num-iter` | `0.1.46` | `MIT OR Apache-2.0` | i128, std |
| `num-rational` | `0.4.2` | `MIT OR Apache-2.0` | num-bigint, num-bigint-std, std |
| `num-traits` | `0.2.19` | `MIT OR Apache-2.0` | default, i128, std |
| `once_cell` | `1.21.4` | `MIT OR Apache-2.0` | alloc, default, race, std |
| `outref` | `0.5.2` | `MIT` | None |
| `parking_lot` | `0.12.5` | `MIT OR Apache-2.0` | default |
| `parking_lot_core` | `0.9.12` | `MIT OR Apache-2.0` | None |
| `percent-encoding` | `2.3.2` | `MIT OR Apache-2.0` | alloc, default, std |
| `pin-project-lite` | `0.2.18` | `Apache-2.0 OR MIT` | None |
| `potential_utf` | `0.1.6` | `Unicode-3.0` | zerovec |
| `proc-macro2` | `1.0.107` | `MIT OR Apache-2.0` | default, proc-macro |
| `quote` | `1.0.47` | `MIT OR Apache-2.0` | default, proc-macro |
| `r-efi` | `5.3.0` | `MIT OR Apache-2.0 OR LGPL-2.1-or-later` | — |
| `r-efi` | `6.0.0` | `MIT OR Apache-2.0 OR LGPL-2.1-or-later` | — |
| `redox_syscall` | `0.5.18` | `MIT` | — |
| `ref-cast` | `1.0.27` | `MIT OR Apache-2.0` | None |
| `ref-cast-impl` | `1.0.27` | `MIT OR Apache-2.0` | None |
| `referencing` | `0.46.10` | `MIT` | default |
| `regex` | `1.13.2` | `MIT OR Apache-2.0` | default, perf, perf-backtrack, perf-cache, perf-dfa, perf-inline, perf-literal, perf-onepass, std, unicode, unicode-age, unicode-bool, unicode-case, unicode-gencat, unicode-perl, unicode-script, unicode-segment |
| `regex-automata` | `0.4.19` | `MIT OR Apache-2.0` | alloc, dfa, dfa-build, dfa-onepass, dfa-search, hybrid, meta, nfa, nfa-backtrack, nfa-pikevm, nfa-thompson, perf, perf-inline, perf-literal, perf-literal-multisubstring, perf-literal-substring, std, syntax, unicode, unicode-age, unicode-bool, unicode-case, unicode-gencat, unicode-perl, unicode-script, unicode-segment, unicode-word-boundary |
| `regex-syntax` | `0.8.12` | `MIT OR Apache-2.0` | default, std, unicode, unicode-age, unicode-bool, unicode-case, unicode-gencat, unicode-perl, unicode-script, unicode-segment |
| `reqwest` | `0.13.5` | `MIT OR Apache-2.0` | None |
| `rustversion` | `1.0.23` | `MIT OR Apache-2.0` | — |
| `scopeguard` | `1.2.0` | `MIT OR Apache-2.0` | None |
| `serde` | `1.0.229` | `MIT OR Apache-2.0` | alloc, default, derive, serde_derive, std |
| `serde_core` | `1.0.229` | `MIT OR Apache-2.0` | alloc, result, std |
| `serde_derive` | `1.0.229` | `MIT OR Apache-2.0` | default |
| `serde_json` | `1.0.154` | `MIT OR Apache-2.0` | default, std |
| `signal-hook-registry` | `1.4.8` | `MIT OR Apache-2.0` | None |
| `slab` | `0.4.12` | `MIT` | None |
| `smallvec` | `1.16.6` | `MIT OR Apache-2.0` | const_generics, const_new |
| `socket2` | `0.6.5` | `MIT OR Apache-2.0` | all |
| `stable_deref_trait` | `1.2.1` | `MIT OR Apache-2.0` | None |
| `syn` | `2.0.119` | `MIT OR Apache-2.0` | clone-impls, extra-traits, full, parsing, printing, proc-macro, visit-mut |
| `syn` | `3.0.10` | `MIT OR Apache-2.0` | clone-impls, default, derive, extra-traits, fold, full, parsing, printing, proc-macro, visit |
| `sync_wrapper` | `1.0.2` | `Apache-2.0` | futures, futures-core |
| `synstructure` | `0.14.0` | `MIT` | default, proc-macro |
| `tinystr` | `0.8.5` | `Unicode-3.0` | zerovec |
| `tokio` | `1.54.1` | `MIT` | bytes, default, io-util, libc, macros, mio, net, process, rt, signal-hook-registry, socket2, sync, time, tokio-macros |
| `tokio-macros` | `2.7.2` | `MIT` | None |
| `tower` | `0.5.3` | `MIT` | futures-core, futures-util, pin-project-lite, retry, sync_wrapper, timeout, tokio, util |
| `tower-http` | `0.6.11` | `MIT` | follow-redirect, futures-util, tower |
| `tower-layer` | `0.3.3` | `MIT` | None |
| `tower-service` | `0.3.3` | `MIT` | None |
| `tracing` | `0.1.44` | `MIT` | attributes, default, std, tracing-attributes |
| `tracing-attributes` | `0.1.31` | `MIT` | None |
| `tracing-core` | `0.1.36` | `MIT` | once_cell, std |
| `try-lock` | `0.2.5` | `MIT` | None |
| `unicode-general-category` | `1.1.0` | `Apache-2.0` | None |
| `unicode-ident` | `1.0.27` | `(MIT OR Apache-2.0) AND Unicode-3.0` | None |
| `url` | `2.5.9` | `MIT OR Apache-2.0` | default, std |
| `utf8_iter` | `1.1.0` | `Apache-2.0 OR MIT` | None |
| `utf_types` | `1.0.0` | `Apache-2.0 OR MIT` | None |
| `uuid-simd` | `0.8.0` | `MIT` | alloc, detect, std |
| `version_check` | `0.9.5` | `MIT/Apache-2.0` | None |
| `vsimd` | `0.8.0` | `MIT` | alloc, detect, std |
| `want` | `0.3.2` | `MIT` | None |
| `wasi` | `0.11.1+wasi-snapshot-preview1` | `Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT` | — |
| `wasip2` | `1.0.4+wasi-0.2.12` | `Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT` | — |
| `wasm-bindgen` | `0.2.130` | `MIT OR Apache-2.0` | — |
| `wasm-bindgen-futures` | `0.4.80` | `MIT OR Apache-2.0` | — |
| `wasm-bindgen-macro` | `0.2.130` | `MIT OR Apache-2.0` | — |
| `wasm-bindgen-macro-support` | `0.2.130` | `MIT OR Apache-2.0` | — |
| `wasm-bindgen-shared` | `0.2.130` | `MIT OR Apache-2.0` | — |
| `web-sys` | `0.3.107` | `MIT OR Apache-2.0` | — |
| `windows-link` | `0.2.1` | `MIT OR Apache-2.0` | — |
| `windows-sys` | `0.61.2` | `MIT OR Apache-2.0` | — |
| `wit-bindgen` | `0.57.1` | `Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT` | — |
| `writeable` | `0.6.4` | `Unicode-3.0` | None |
| `yoke` | `0.8.4` | `Unicode-3.0` | derive, zerofrom |
| `yoke-derive` | `0.8.4` | `Unicode-3.0` | None |
| `zerocopy` | `0.8.66` | `BSD-2-Clause OR Apache-2.0 OR MIT` | simd |
| `zerocopy-derive` | `0.8.66` | `BSD-2-Clause OR Apache-2.0 OR MIT` | — |
| `zerofrom` | `0.1.8` | `Unicode-3.0` | derive |
| `zerofrom-derive` | `0.1.8` | `Unicode-3.0` | None |
| `zerotrie` | `0.2.5` | `Unicode-3.0` | yoke, zerofrom |
| `zerovec` | `0.11.9` | `Unicode-3.0` | derive, yoke |
| `zerovec-derive` | `0.11.7` | `Unicode-3.0` | None |
| `zmij` | `1.0.23` | `MIT` | None |
