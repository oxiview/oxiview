# Fuzz targets

[English](README.md)

`editing` and `input_session` exercise the same public editor operations as the retained view. `editing` varies Unicode insertions, deletion, undo and selection offsets. `input_session` varies marks, replacements, cancellation, invalid ranges, stale callbacks and focus transfers. The stable workspace test runs the checked-in seeds and deterministic generated sequences through the same checks. [Shared scenarios](scenarios.rs) · [Stable regression test](../examples/markdown-editor-oxi/tests/edit_corpus.rs)

`oxi_syntax` exercises `oxiview_syntax::analyze` in Rust, `.oxi` module, and `.oxi` fragment modes. It checks recovery on incomplete prefixes that simulate mid-edit source and verifies that byte ranges are ordered and that all endpoints and offsets fall on UTF-8 character boundaries within the input. [Syntax scenarios](syntax_scenarios.rs) · [Syntax regression test](../crates/oxiview-syntax/tests/syntax_corpus.rs) · [ADR-0059](../docs/adr/0059-rust-builder-primary-and-frozen-oxi-sugar.md)

With a compatible nightly and `cargo-fuzz` installed, run these from the repository root. Supply a writable corpus as the first directory so generated inputs stay in the build tree. Preserve minimized failures under `fuzz/seeds/` with their regression test.

```sh
mkdir -p target/xtask/fuzz/editing/corpus target/xtask/fuzz/input_session/corpus target/xtask/fuzz/oxi_syntax/corpus
cargo +nightly fuzz run editing target/xtask/fuzz/editing/corpus fuzz/seeds/editing -- -max_total_time=60 -max_len=384
cargo +nightly fuzz run input_session target/xtask/fuzz/input_session/corpus fuzz/seeds/input_session -- -max_total_time=60 -max_len=384
cargo +nightly fuzz run oxi_syntax target/xtask/fuzz/oxi_syntax/corpus fuzz/seeds/oxi_syntax -- -max_total_time=60
```

The isolated tooling workspace also builds the three libFuzzer targets directly with LLVM SanitizerCoverage on stable Rust. An explicit target keeps the flags on target code. For the Apple silicon acceptance machine, build and run as follows.

```sh
RUSTFLAGS='-Cpasses=sancov-module -Cllvm-args=-sanitizer-coverage-level=4 -Cllvm-args=-sanitizer-coverage-inline-8bit-counters -Cllvm-args=-sanitizer-coverage-pc-table -Cllvm-args=-sanitizer-coverage-trace-compares' \
  cargo build --locked --release --manifest-path fuzz/Cargo.toml --bins --target aarch64-apple-darwin --target-dir target/xtask/fuzz/build
mkdir -p target/xtask/fuzz/editing/corpus target/xtask/fuzz/input_session/corpus target/xtask/fuzz/oxi_syntax/corpus
target/xtask/fuzz/build/aarch64-apple-darwin/release/editing target/xtask/fuzz/editing/corpus fuzz/seeds/editing -max_total_time=60 -max_len=384
target/xtask/fuzz/build/aarch64-apple-darwin/release/input_session target/xtask/fuzz/input_session/corpus fuzz/seeds/input_session -max_total_time=60 -max_len=384
target/xtask/fuzz/build/aarch64-apple-darwin/release/oxi_syntax target/xtask/fuzz/oxi_syntax/corpus fuzz/seeds/oxi_syntax -max_total_time=60
```

Record executions, coverage, corpus growth, duration and crash artifacts. The direct build instruments coverage. A sanitizer campaign can use the nightly tooling path. [Toolchain policy](../docs/adr/0020-cargo-workspace-xtask-stable.md)
