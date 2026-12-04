# 0072. Plugins live in their own repository

Status: accepted (0.8.11)

Replaces the catalogue and "official repository" parts of ADR 0054. The
engines (ADR 0068) and provided functions (ADR 0070) stand.

## Context

The program carried four plugins in `plugins/` and `examples/`, and the
official catalogue was that folder. A plugin could not be released without a
Pairnox release, the program had code that only one plugin used (the
perceptual picture hash and its cache), and tests and docs named plugins.
Plugins are installed from Git at whatever commit is on the branch, with no
hash to check and no way to say "this version works with that Pairnox".

## Decision

- **The program depends on no plugin.** `plugins/` and `examples/` are gone
  from this repository, with the code only they used (`imageHash`, the image
  hash and its cache). Names of plugins do not appear in the code or the
  tests. Nothing is migrated: someone with a former bundled plugin installed
  is told once, at start, to install it again from the catalogue (and to allow
  it again).
- **One repository, `pairnox-plugins`**, is the official catalogue
  (`catalog_url` in the settings replaces its address; empty is the built-in
  one). It is a Cargo workspace with a folder per plugin, tests under each,
  and `catalog/NAME.json` with the releases. Tags are `NAME-vX.Y.Z`.
- **A release is a zip** made by `pnxr plugin pack`: `plugin.json` (with the
  `sha256` of `plugin.wasm`), the module or script, README and LICENSE, plus
  `release.json` beside it (version, api, `min_pnxr`, sha256 of the zip, commit,
  Rust and Pairnox versions, operations used, `provides`, `requires`). A
  catalogue entry holds the url and the sha256; the installer downloads over
  https, checks the hash, unpacks with limits (no `..`, absolute paths, links,
  encrypted entries, nested folders, more than 64 files or 128 MiB), builds
  in a `.install-*` folder and moves it into place in one step. A release can
  be `yanked` with a reason. An older version never replaces a newer one
  without `--downgrade`; a plugin from another origin replaces an installed one
  only after a confirmation.
- **Compatibility is by operations, not by api number.** A release works with a
  Pairnox that has every operation it calls, with the meaning it had
  (`pnxr_api::unavailable_ops`); `min_pnxr` can add a floor. The check is in
  the installer and the runner (a plugin that cannot run says "requires newer
  Pairnox") and, before downloading, in the catalogue entry's `ops`. API 2 is
  frozen in 0.8.11 (`api/released/2.toml`, without `imageHash`).
- **`provides` and `requires`** are in the catalogue; installing a plugin that
  requires a function nobody provides proposes the plugin that does.
- **Plugins are tested like code.** `tests/cases.json` lists cases for each
  command, panel column and provided function; `pnxr test` runs them and
  fails when one has no case (`--require-cases`). `pnxr plugin build` and
  `pack` stage `dist/NAME` without touching the source.
- **Tools for the other repository.** Each Pairnox release also publishes the
  `pnxr` command line (Linux, Windows, macOS, with `SHA256SUMS`) so that the
  plugins' CI uses the same program as the users. `pnxr-sdk` carries its own
  version and the `API` it is written for, for publishing on crates.io.
- A repository without `catalog/` is still read from `plugins/*/plugin.json`
  (ADR 0054), so third-party repositories keep working.

## Consequences

- A plugin is released without a Pairnox release, and a Pairnox release
  without the plugins. The catalogue can be mirrored (`catalog_url`,
  `file://` zips) for offline use.
- A new operation never breaks an old plugin; a plugin using a new one is
  listed as requiring a newer Pairnox until the user updates.
- The picture-similarity code is the plugin's, no longer shared with the program.
