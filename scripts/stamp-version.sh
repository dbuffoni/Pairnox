#!/usr/bin/env bash
# Writes the version of a release tag into the Cargo workspace, so the program
# built for the tag reports that version (About, `pnxr --version`) and nobody
# has to bump Cargo.toml by hand before tagging.
#
#   scripts/stamp-version.sh v0.9.4    # tag form
#   scripts/stamp-version.sh 0.9.4     # plain form
#
# It only changes the working copy of the build (Cargo.toml and Cargo.lock);
# nothing is committed. Local builds keep the version written in Cargo.toml.
set -euo pipefail

tag="${1:?usage: stamp-version.sh vX.Y.Z}"
version="${tag#v}"
if ! [[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
    echo "stamp-version: '$tag' is not vX.Y.Z" >&2
    exit 1
fi

cd "$(dirname "$0")/.."

# Only the line under [workspace.package]; member crates inherit it.
# (-i.bak works the same with GNU sed on Linux and BSD sed on macOS.)
sed -i.bak -E '/^\[workspace\.package\]/,/^\[/ s/^version = "[^"]*"/version = "'"$version"'"/' Cargo.toml
rm -f Cargo.toml.bak

if ! grep -q "^version = \"$version\"" Cargo.toml; then
    echo "stamp-version: no version line under [workspace.package] in Cargo.toml" >&2
    exit 1
fi

# Brings the workspace crates in Cargo.lock to the same version, so
# `cargo build --locked` still accepts the lock file.
cargo update --workspace

echo "stamp-version: workspace version is now $version"
