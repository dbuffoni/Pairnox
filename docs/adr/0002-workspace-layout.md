# 0002. Workspace layout and crate boundaries

- Status: Accepted
- Date: 2026-11-15

## Context

The architecture lists the crates `pnxr-vfs`, `pnxr-providers`, `pnxr-ops`,
`pnxr-transfer`, `pnxr-index`, `pnxr-proto` and `pnxr-script`. Implementation showed
a few needs that do not fit cleanly in that list.

## Decision

All crates live in `crates/` in one Cargo workspace. Shared dependency
versions are declared once in `[workspace.dependencies]`. In addition to
the crates of the architecture:

- **`pnxr-hash`** holds streaming checksums (BLAKE3, XXH3, SHA-256). It is
  needed by providers (server-side hashing), by `pnxr-ops` (verification) and
  by the CLI, and must not drag `pnxr-ops` into provider crates.
- **`walk`** (recursive traversal) lives in `pnxr-vfs`, because both
  `pnxr-ops` and `pnxr-index` need it and it only depends on the `Provider`
  trait.
- **`pnxr-providers::memory`**: an in-memory provider with configurable
  capabilities. It is the reference implementation of the trait semantics
  and lets tests simulate weak backends (no atomic rename, no resume)
  without network servers.
- **Retry** of failed steps is implemented in `pnxr-ops::Executor` (as
  `RetryPolicy`) rather than in `pnxr-transfer`, because the executor is the
  only place that knows which steps run in a parallel batch. `pnxr-transfer`
  decides the policy; `pnxr-ops` applies it.

The crate dependency direction is strictly
`pnxr-vfs ← pnxr-hash ← pnxr-providers / pnxr-ops ← pnxr-transfer ← front ends`.

## Consequences

Crates stay small and individually testable. Front ends (CLI, TUI, GUI,
agent) never talk to concrete providers directly; they go through a
`ProviderRegistry`.
