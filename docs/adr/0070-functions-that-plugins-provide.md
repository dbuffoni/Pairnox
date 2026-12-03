# 0070. Functions that plugins provide

- Status: Accepted
- Date: 2026-12-03

## Context

Scripts and plugins could only use the operations of `api/pnxr-api.toml`.
Everything else a plugin knew how to do (read a tag, count words, talk to a
service) stayed inside it, and another script that needed it had to copy the
code. Daniele asked (2026-12-03) that plugins can introduce new APIs that
scripts call, with permissions, versions checked against the spec file, a
coherence check in the build and tests on both engines.

## Decision

- **A plugin declares functions** in `apis` of `plugin.json`: `namespace.name`
  (two lowercase identifiers), arguments and result in the notation of the
  spec, a `version` of its own (default 1). It implements them as the command
  `api:namespace.name`: the call is in `context.api` (`name`, `args`), and the
  answer goes to `reply(value)`. Rhai and WASM plugins do it the same way,
  because `reply` and `call_api` are operations of the host (`pnxr-host`).
- **A script or plugin calls one** with `call_api("namespace.name", [args])`
  (`call_api("namespace.name@2", ..)` asks for at least version 2). The host
  finds the installed plugin that provides it (the first by name when
  several do), refuses a plugin the user has not allowed, checks the
  version and the number of arguments, runs it and returns its reply. A
  provider can fail with any error code; the caller catches it like any
  other.
- **Permissions.** A plugin names the functions it calls in
  `permissions.apis` (`namespace.name` or `namespace.*`), shown in words in
  the question the user answers; a change asks again. A function runs with the
  provider's own permissions *narrowed to what the caller may touch too*
  (`Permissions::limited_by`): a plugin cannot use another to reach a file it
  could not reach itself. Programs and hosts stay the provider's own, since
  they are not data the caller passes. The user's own scripts and `pnxr run
  --allow-api` get the functions they name (`*` for all). Calls nest at most 4
  deep (`MAX_API_DEPTH`), so two functions cannot call each other forever.
- **The spec file** declares two operations (`callApi`, `reply`), the new
  `apis` permission and *standard namespaces* (`[[namespace]]`, with
  `[[namespace.function]]`): the contract, since an API version, of functions
  every plugin must follow when it provides one in that namespace (`text.stats`
  is the first). Other namespaces belong to the plugin author and are checked
  for form only; `pnxr` is reserved. The lifecycle of ADR 0067 covers the
  namespaces: removing or changing a standard function breaks the version,
  adding one does not, and the changelog lists them.
- **Coherence.** `Plugin::check_api` (run by `pnxr plugin build`, `pnxr test`
  and the test of the bundled plugins) checks that the manifest's functions
  are well-formed and follow the standard contract, that the plugin asks for
  the `apis` permission when it calls, and that every `call_api("name")` with
  a literal name is allowed by `permissions.apis` and exists in the standard
  namespace it names. The `api` job of CI runs these tests, and the engine
  tests, so a function cannot change on one engine only.
- **Versions of a function.** Raising `version` is for compatible additions (an
  optional argument, a field of the result); callers can require a minimum. A
  change that breaks callers needs a new name, as in the spec file.

## Consequences

- Plugins can build on each other without copying code; the first
  consumer is `text-tools`, which provides `text.stats` and uses it.
- A call starts another plugin and waits for it: it takes that plugin's time
  and memory limits, and counts in the caller's time.
- A function is addressed by name only; two plugins that provide the same
  name make the choice stable (by plugin name) but not configurable. If that
  matters, a setting can choose later.
- A script that runs in a front end without plugins gets `Unsupported`.
