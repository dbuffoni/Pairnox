# Spike: Rhai as the language of scripts

Card: "Rhai spike" (0.8.5). Result: **go**, Rhai is the script language
(ADR 0068).

## The question

Can a model (and a person) write the scripts people ask for, from the guide
alone, in a language that runs in process with exact limits and no way out of
the sandbox?

## What was done

- Twelve typical requests (rename by pattern, sort by type, remove empty
  files, find the largest, copy newer files, summarise a folder, and so on)
  written as a model writes them from `crates/pnxr-rhai/GUIDE.md`, run on a
  fixed folder, and checked file by file. They are the regression suite of the
  language and of the API: `crates/pnxr-rhai/tests/spike.rs` with the scripts
  in `tests/spike/scripts`.
- The language was registered with the host's functions (names are the spec's
  in snake_case), with `Entry` maps, `Blob` for bytes and errors as maps with a
  `code`.
- Limits: memory is counted by the size of strings, lists and maps (the
  limit of the script), the time limit and the stop signal are checked every
  few operations, and a script cannot reach anything but the host's functions.

## Findings

- The twelve scripts pass. The points a script writer trips on are in the
  guide: backtick strings for interpolation, integer division (`7 / 2` is 3),
  `for i in 0..n`.
- Bytes iterate as numbers, so loops over a blob use an index.
- `log(())` prints `()`; the guide says so.
- Start time is a few milliseconds: no engine to load.
- Rhai is slow for heavy computing (a loop over millions of items): that is
  what WASM plugins are for (spike: wasm-engine.md).

## Decision

Rhai for scripts and for simple plugins, WASM for plugins that compute. One
API, one host, two thin adapters.
