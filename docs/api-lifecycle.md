# Lifecycle of the plugin API

The API is declared in [`api/pnxr-api.toml`](../api/pnxr-api.toml) (ADR 0067).
Plugins say which version they are written for with `"api"` in `plugin.json`
(1 when missing). Api 1 is the TypeScript API; **api 2** is the Rhai and WASM
API, released in 0.8.11 and frozen (`api/released/2.toml`). The next change
that breaks it opens api 3.

What decides whether a plugin runs is not this number but the operations it
calls (ADR 0072): a plugin of any `api` runs when every operation it uses is in
the program with the meaning it had.

## States of a version

- **Open**: the version in `api/pnxr-api.toml` that no release has shipped.
  It may change freely.
- **Released**: copied to `api/released/<version>.toml` when the release that
  ships it is made. Never edited again: the tests compare it with the
  spec and fail on any breaking change to it.

## What may change without a new version

Adding an operation (with `since` set to the current version), an optional
argument at the end, an error code, a permission or a kind of plugin.

## What needs a new version

Removing or renaming an operation, an error code, a permission or a kind;
changing an argument, a result or the permission an operation needs. Raise
`[api] version`, keep the old file in `api/released/`, and say in
CHANGELOG.md what plugin authors must change. `cargo test -p pnxr-api` fails
when a breaking change is made without raising the version.

## Deprecation

Mark an operation `deprecated = <version>`. It keeps working for at least one
more version; the checks warn about it, and it may be removed in a later
version.

## Checks

- `cargo test -p pnxr-api`: the spec is valid, frozen versions are intact,
  nothing breaks the version before it.
- `cargo test -p pnxr-script --test api_spec`: the engine's declarations match
  the spec of the API it implements, and a plugin's calls are checked by
  `Plugin::check_api` (they exist, with its permissions).
- The plugin build step (`pnxr plugin build`) runs the same
  check for a plugin written by anyone.
