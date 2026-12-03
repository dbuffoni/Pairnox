# 0068. Rhai and WASM engines, one host

- Status: Accepted
- Date: 2026-12-03

## Context

Scripts and plugins ran on V8 (TypeScript, API 1). V8 added 30 to 40 MB to
`pnxr`, did not build for every target we ship, needed a `pnxr` next to the
window to run a plugin there, and could not be limited exactly in memory or
time. Daniele decided (2026-12-02) to replace it: scripts in a small
language run in process, plugins that compute compiled to WebAssembly, and a
new API (**api 2**, ADR 0067) that starts clean. Old TypeScript scripts and
plugins are deleted outright, with a note at the first start.

## Decision

- **One host, written once.** `pnxr-host::Host` has every operation of
  `api/pnxr-api.toml`, checks the permissions, uses the providers and copy
  engine of the panels, and fails with `HostError`, which carries one of the
  stable error codes. Nothing in it knows Rhai or WASM.
- **Two thin engines.** `pnxr-rhai` (scripts, `.rhai`) and `pnxr-wasm`
  (`.wasm`, on wasmi) only translate calls into calls of the host. The
  functions of Rhai are the operations in snake_case; a test checks that every
  operation of the spec is registered (`pnxr-rhai/REFERENCE.txt`).
- **The WASM ABI is one import.** `pnxr.call(ptr, len) -> u64` takes a JSON
  request (`{"op": ..., "args": [...]}`) and returns a JSON answer
  (`{"ok": ...}` or `{"error": {"code", "message"}}`). The module exports
  `memory`, `pnxr_alloc`, `pnxr_free`, `pnxr_abi` (the API version) and
  `pnxr_entry` (the command). Adding an operation never changes the ABI. The
  Rust SDK `pnxr-sdk` wraps it; any language that builds to `wasm32` works.
  The operations a module uses are found by markers in its data
  (`pnxr-op/NAME`), so the checks run on a module without running it.
- **Limits.** Time and cancellation by fuel slices (a stop is noticed in
  milliseconds), memory exact (WASM) or by the size of values (Rhai).
- **Trust of a module.** `plugin.json` carries the `sha256` of `plugin.wasm`
  (required); it is checked when the plugin is loaded and before each run,
  the catalogue shows it, and official plugins are built in CI from the
  source in the repository.
- **Dialogs are the program's own.** `alert`, `confirm`, `prompt`, `pick`,
  `form` and `show_results` reuse the existing dialogs and their key rows
  (`hints.rs`; Ctrl+A is not offered: it is the AI key). The script waits
  while the dialog is open; closing it cancels the call (nothing is
  returned). Asks queue when another dialog is open.
- **Jobs.** `copy`, `move` and `delete` are jobs of the transfer queue (they
  show in the jobs window, can be paused or cancelled, and the plugin goes on
  when they end).
- **Network, store, clipboard.** `fetch` needs hosts in `permissions.network`
  (https only, by name, never local addresses). Each plugin has a private
  store of up to 1 MiB. `set_clipboard` writes; nothing reads it. `navigate`
  and `select` act on the active panel.
- **Events.** A plugin may declare handlers (`events` in the manifest) for
  `folder-changed`. Local folders are watched, remote ones looked at every 30
  seconds; a change is debounced, a handler runs at most N times a minute and
  never twice at once, and its own changes do not start it again. It needs the
  `events` permission and the user's yes, shown in words.
- **Tooling.** `pnxr plugin new/build/pack` make, build (Rust to WASM, and the
  API check of ADR 0067) and pack a plugin with its sha256. CI builds every
  plugin of the repository and checks it. `api-changes` makes the changelog of
  the API from the spec files and fails a breaking change that keeps the
  version.

## Consequences

- `pnxr` is 30 to 40 MB smaller; `pnxr-gui` runs plugins in process, with no
  sibling program. The server builds have no engines.
- Plugins that need speed are written in Rust; most are Rhai.
- API 1 is frozen (`api/released/1.toml`) and no longer implemented.
- The spikes behind the choices: `docs/spikes/wasm-engine.md`,
  `docs/spikes/rhai.md`.
