# Spike: wasmi as the engine of WASM plugins

Card: "wasmi spike with benchmarks" (0.8.5). Result: **go**, wasmi is the
engine of `pnxr-wasm` (ADR 0068).

## What was measured

All numbers from a cloud container (x86_64 Linux), release profile, one run;
use them for the order of magnitude. The measurements are in the repository
and run on request:

```sh
cargo test --release -p pnxr-wasm   --test run         measure -- --ignored --nocapture
cargo test --release -p pnxr-script --test spike_wasm  -- --ignored --nocapture
```

| Question | Result |
| --- | --- |
| The real plugin (`image-duplicates`, 186 KB module) on 10,000 pictures of 32×32 | 18 s end to end: every file is listed, read, decoded and hashed by the host, and grouped by the module. |
| Host calls a second through the ABI (`join`, no I/O) | about 950,000 a second. |
| Host calls a second that do I/O (`exists` on a local file) | about 13,000 a second: the cost is the hop to the host's runtime and the filesystem, not the interpreter. A plugin should ask for many things at once (`list` returns every entry) rather than call `exists` for each. |
| A module that never ends, time limit of 200 ms | stopped after 201 ms. |
| The user cancels (stop signal) | noticed 2 ms after it is set (fuel slices of the interpreter check the signal). |
| Memory limit | exact: the module's memory cannot grow past the limit; a script that asks for more ends with "used more than N MiB". |

The target of 100,000 host calls a second holds for the ABI and for calls
that do not touch the filesystem. Calls that do are limited by the host
operation, which is the same code the panels use.

## Why wasmi

- Pure Rust, no JIT: builds on every target (Windows, macOS arm64, musl)
  with the toolchain we already use, and works where executable memory is
  forbidden. A JIT (wasmtime) would add 10+ MB and a build per target.
- Fuel metering makes time limits and cancellation exact without threads or
  signals.
- Eager compilation is needed (lazy translation consumes fuel in the middle
  of a run and made modules fail with "out of fuel"): the module is
  translated when it is loaded, and the cost is a one-off of milliseconds.
- The interpreter is recursive in debug builds: the engine runs on a thread
  with a 128 MB stack, as `pnxr_wasm::run` does.

## Sizes

The V8 engine added 30 to 40 MB to `pnxr`: the release `pnxr` was 81.5 MB
(CI, 2026-11-16 baseline) and is now **40.7 MB** (this machine, x86_64,
`cargo build --release -p pnxr-cli`), with the terminal UI, the AI helpers
and both engines in; idle memory of `pnxr agent --stdio` is 12.5 MB. The plugin SDK adds
nothing to the program. The numbers of the rest (`pnxr-gui`, the AppImage,
the musl agent) are measured by `release.yml` with `scripts/footprint.py`
against the budgets: `pnxr` 90 MB, `pnxr-gui` 35 MB, AppImage 90 MB, agent
16 MB (the budgets of `pnxr` and the AppImage can come down now). The window
no longer needs a `pnxr` next to it to run plugins: both programs run them in
process.

## Platforms

`wasmi` and `rhai` are pure Rust with no build script that needs a C
compiler, so the targets of the release (Windows, macOS arm64, the musl
agent) build like the rest of the code; the agent has no scripting at all
(`scripting` is off in its build) and its size does not change. The
plugin build step (`pnxr plugin build`) needs `wasm32-unknown-unknown`
(`rustup target add wasm32-unknown-unknown`), only on the machine that
builds a plugin.
