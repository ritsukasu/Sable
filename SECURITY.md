# Security

Sable opens files from other people, so every loader is treated as hostile.

## What is checked

`crates/io/tests/hostile_files.rs` runs on every build and feeds Sable:

- damaged copies of a real project and a real PNG (truncated, bit-flipped,
  overwritten, padded) — none may panic or take more than 10 seconds;
- random noise under every extension Sable opens — all must be refused;
- a Photoshop file, a PNG and a project that claim canvases of billions of
  pixels — all must be refused before anything that big is allocated;
- artboard and slice names such as `../../escape`, `C:\Windows\evil` and
  `con` — exported files must stay inside the chosen folder.

Other guards: the engine and the file crate forbid `unsafe` code; a picture
may be at most 32,768 pixels a side and 100 megapixels; a project may hold at
most 4,096 layers; filter settings are clamped, so NaN or infinity cannot
crash them (`crates/core/tests/stress.rs`, `filters_more.rs`).

## What is not checked

- Sable has not been run under a fuzzer such as `cargo fuzz` for hours; the
  tests above are a fixed, repeatable sample, not proof.
- Dependencies (`image`, `ag-psd`, `serde_json`, egui) are not audited here.
  Run `cargo audit` before a release.
- A recorded action is a list of commands. Running an action you did not make
  runs its commands on your pictures, the same as any macro.

## Reporting a problem

Open a GitHub issue, or a private security advisory for anything that could
harm someone who opens a file.
