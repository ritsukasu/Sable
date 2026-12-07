# Contributing

Thanks for taking an interest. Bug reports, small fixes and larger features are all welcome.

## Getting set up

Windows 10 or 11 and Rust 1.85 or newer. The MSVC toolchain (Visual Studio Build Tools with
"Desktop development with C++") is what the release build uses.

Then:

```sh
cargo run --release      # the app
cargo test --workspace   # the suite
```

Debug builds compile dependencies with optimisations (see `[profile.dev.package."*"]`), so the
pixel loops stay usable while you work.

## Before you open a pull request

```sh
cargo fmt --all
cargo clippy --workspace --all-targets   # CI treats warnings as errors
cargo test --workspace
```

## How the code is laid out

`sable-core` is the engine and knows nothing about files or windows. It forbids `unsafe`, and that
should stay true. `sable-io` handles formats. `sable` is the application, `sable-cli` the
headless front end.

Both front ends act on the document through the `Command` enum in `sable-core`. Adding an
operation means adding a variant there and handling it in `Document::apply`; the undo history and
the CLI pick it up for free. Please add the UI entry point in the same change, so a feature is
never reachable from only one of them.

## What a good change looks like

- **A test that would have failed before.** Pixel work is easy to get subtly wrong — a blur that
  darkens edges, a resize that fringes on transparency. Assert on actual pixel values.
- **Straight (non-premultiplied) alpha in storage, premultiplied while averaging.** Blur, resize
  and thumbnails all average pixels; doing that on straight alpha pulls transparent black into the
  result.
- **One undo step per user action.** Live previews must be discarded before the real command runs,
  or the stroke lands twice.
- **Comments that explain why.** The what is already in the code.

## Reporting a bug

Tell us the platform, what you did, what happened and what you expected. If it involves a document,
a `.sable` file or the `sable-cli` script that reproduces it is the fastest possible report.
