# pnxr-sdk

Write a [Pairnox](https://github.com/dbuffoni/Pairnox) plugin in Rust. The operations
of the scripting API are functions (`fs::list`, `fs::read_text`, `fs::read_bytes`,
`ui::…`), and `pnxr_sdk::entry!` exports what the host calls. The crate is
built to `wasm32-unknown-unknown`; `pnxr plugin new NAME --rust` makes a plugin
that uses it, `pnxr test` tries it and `pnxr plugin pack` makes the release zip.

`pnxr_sdk::API` is the scripting API the version of the crate is written for.
Plugins and their catalogue are in
[pairnox-plugins](https://github.com/dbuffoni/pairnox-plugins); the guide is
`docs/plugins.md` of the Pairnox repository (ADR 0072).
