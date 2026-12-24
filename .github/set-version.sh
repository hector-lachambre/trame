#!/usr/bin/env bash
# Writes a version in Cargo.toml and in Cargo.lock.
set -euo pipefail

sed -i.bak "s/^version = .*/version = \"$1\"/" Cargo.toml
rm Cargo.toml.bak
cargo update --workspace
