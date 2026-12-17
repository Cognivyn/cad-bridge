# cad-bridge task runner — single entry point for all local tasks.
set shell := ["bash", "-c"]

default: test

# Run the full Rust workspace test suite.
test:
    bun run test:rust

# Format check, Rust lint and docs (what CI's lint job runs).
lint:
    cargo fmt --all -- --check
    bun run lint:rust
    bun run doc:rust

fmt:
    cargo fmt --all

# Build JS packages (Turborepo) and the Rust CLI in release mode.
build:
    bun run build

# Convert a DWG to DXF: just convert input.dwg out.dxf
convert input out:
    cargo run --release -p cad-bridge-cli -- convert {{input}} --dxf {{out}} --audit

# Show container info for a DWG.
info input:
    cargo run --release -p cad-bridge-cli -- info {{input}}

# Install JS workspace dependencies (Bun workspaces) and lefthook git hooks.
install:
    bun install

# Install only the lefthook git hooks.
hooks:
    bun scripts/install-hooks.ts

# JS package checks via Turborepo (native binding build is M9).
node-test:
    bun run test:js

# Full JS+Rust check pipeline (format, lint, type-check, test).
check:
    bun run check

# Python package checks (wheel build is M10).
python-test:
    python -m pytest tests/python -q

# Fuzz smoke (requires cargo-fuzz + nightly).
fuzz:
    cargo +nightly fuzz run fuzz_container -- -runs=10000
