# 0066. A version for the scripting API, and stable error codes

- Status: Accepted
- Date: 2026-12-02

## Context

Plugins and scripts use the `pnxr` API (ADR 0015, 0016). A plugin could say
which Pairnox it needs (`min_pnxr`), but nothing said which API it was written
for, so the API could not change without a risk of breaking plugins in other
people's repositories. Errors were matched on their text, except
`PermissionDenied`. The analysis of a larger plugin architecture
(`analysis/plugin-integration-v8.md`, phase 0) asked for both to be fixed
before the API grows.

## Decision

- **`API_VERSION`** (`pnxr-script`) is 1. It is shown to scripts as
  `pnxr.apiVersion`. It rises only when a change could break a plugin written
  for the version before: removing or changing a function, a result or an error
  code. New functions, new optional fields and new error codes do not raise it.
- **`"api"` in `plugin.json`** is an optional whole number, 1 when missing. A
  plugin that asks for a higher number than this Pairnox has cannot be
  loaded; the catalogue lists it as "requires newer Pairnox" (the same path as
  a manifest with a field this version does not know), and installing it says
  to update Pairnox. `"api": 0` is refused. `min_pnxr` stays as it is.
- **Error codes.** Every error of a `pnxr` function has `error.code`, and the
  error's class has the same name: `PermissionDenied`, `NotFound`, `Conflict`
  (already exists, folder not empty), `WrongKind` (a folder where a file is
  expected, or the reverse), `Unsupported`, `InvalidArgument` (also a
  `TypeError`), `Cancelled` and `Failed` (anything else; its name stays
  `Error`). The message is for people and may change. Provider errors are mapped
  from `VfsError` in one place (`error_class` in `ops.rs`).
- Mistakes in how a function is called (a path that is not a string) still
  throw a plain `TypeError`, without a code.

## Consequences

- Scripts that matched on `e.name === "PermissionDenied"` or on the message
  keep working. Errors that were `Error` with a message now often have a more
  specific name; code that tested `e.name === "Error"` for those would change,
  which we accept (no known plugin does).
- Later changes to the API (permissions for the network, dialogs, the job
  queue) can say which API version they belong to, and an old Pairnox refuses
  a plugin that needs them instead of failing in the middle of a run.
- `pnxr run --types` and `--guide` describe the codes, so an AI assistant
  writes `error.code` checks.
