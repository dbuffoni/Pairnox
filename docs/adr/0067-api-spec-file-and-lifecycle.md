# 0067. The API in one spec file, with a lifecycle

- Status: Accepted
- Date: 2026-12-02

## Context

The scripting API was written three times: in Rust (the V8 operations), in
TypeScript declarations (`pnxr.d.ts`) and in the guide. Nothing checked that
they agreed, and nothing checked a plugin against the API. The move to Rhai
scripts and WASM plugins (`analysis/rhai-wasm-replace-v8.md`) adds two
engines and an SDK, so a single source is needed. Daniele decided (2026-12-02)
that the new API starts at **api 2**; api 1 is the TypeScript API of ADR 0066
and stays as it is.

## Decision

- **`api/pnxr-api.toml`** declares the API: its version, the error codes, the
  permissions, the kinds of plugin (by the extension of `main`) and every
  operation (name, arguments, result, the permission it needs, `since`,
  `deprecated`). It is the only place where the API is described.
- The crate **`pnxr-api`** reads it (embedded at build time) and offers
  `check_manifest`, `check_source` (a plugin calls only operations that exist,
  in the version it declares, with the permissions it asked for),
  `spec_for(version)` and `breaking_changes`.
- **Everything else is checked against it by tests**, which fail when they
  disagree: today the V8 declarations against the frozen api 1 (operations,
  error codes, version), and every plugin of `plugins/`
  (`Plugin::check_api`). The engines and the SDK that come next are generated
  from the file or tested against it in the same way, and the plugin build
  step runs the same check.
- **Lifecycle** (`docs/api-lifecycle.md`): a version is open until released.
  When released, its spec is copied to `api/released/<version>.toml` and never
  edited. Adding an operation, an optional argument or an error code does not
  raise the version; removing or changing anything does. The tests compare
  the spec with the frozen files and with the version before it, so a breaking
  change without a new version cannot be merged.
- Plugins may be Rhai (`main.rhai`) or WASM (`plugin.wasm`), with one manifest
  and the same permissions (decision of 2026-12-02); the spec lists both as
  kinds from api 2. TypeScript (`.ts`, `.js`) is a kind of api 1 only.

## Consequences

- Api 1 plugins keep loading while V8 exists and are refused by engines that
  only know api 2, with the message of ADR 0066.
- A plugin author gets one answer to "is this call in the API?", from the
  build step and from CI, before the plugin reaches the catalogue.
- Changing the API is a change to one file plus the engines' glue, and
  the tests say what is missing.
