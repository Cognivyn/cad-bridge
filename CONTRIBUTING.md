# Contributing to cad-bridge

Thanks for helping make a free, open DWG → DXF converter. This project is
dual-licensed under **MIT OR Apache-2.0** and stays permissively licensed. By
contributing you agree to license your contribution under MIT OR Apache-2.0 and
to the [Code of Conduct](CODE_OF_CONDUCT.md).

## Ground rules

1. **Specification only.** Implement from the ODA Open Design Specification for
   .dwg files, the Autodesk DXF Reference, or your own experiments with
   license-cleared files. Cite the spec section in a comment (e.g.
   `// ODA spec §4.7 Compression`). See [`docs/provenance.md`](docs/provenance.md).
2. **No copied code.** Do not read, paste, translate or paraphrase third-party
   source code while contributing. Do not paste code from proprietary SDKs.
   Only MIT/Apache-2.0-compatible material may enter the tree.
3. **Record behavioural differences.** Where the specification is ambiguous or
   real files need an interoperability fix, document it in
   [`docs/spec-notes.md`](docs/spec-notes.md).
4. **No silent fixes.** If a field cannot be decoded, fail that object with its
   handle and type, keep decoding the rest of the file, and never fabricate
   values.
5. **No invented APIs or dependencies.** Verify any new crate/npm/PyPI package
   exists and is MIT/Apache-2.0 compatible before adding it. The pure-Rust core currently
   has zero third-party dependencies — keep it that way where practical.
6. **Pure-Rust crates stay binding-free.** `pyo3`, `napi` and `wasm-bindgen`
   belong only in their binding crates.

## Development workflow

AI coding agents should read [`AGENTS.md`](AGENTS.md) first.

```sh
bun install                  # also installs the lefthook git hooks
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
python -m pytest tests/test_fixtures.py -q   # needs ezdxf
bun run test:js
bun run lint:js
bun run type-check
bun run check                # the same check the pre-push hook runs
```

### Git hooks (lefthook)

`bun install` runs `scripts/install-hooks.ts`, which installs the hooks from
[`lefthook.yml`](lefthook.yml) (using this repo's `.git/hooks` even when a
global `core.hooksPath` is configured):

- **pre-commit** (fast, staged-file aware): `cargo fmt --check` for changed
  Rust files, JS lint for changed packages, `compileall` for changed Python.
- **pre-push**: the full `bun run check` (fmt, clippy, JS type-check/lint/test,
  Rust tests).

Skip hooks for WIP with `LEFTHOOK=0 git commit …` / `git push --no-verify`;
never bypass them in CI. CI uses path filters (`.github/workflows/ci.yml` →
`changes` job) so only the affected jobs run: Rust changes → lint + 3-OS tests,
JS changes → Bun/Turborepo job, Python changes → compileall/unittest.

Fixtures are user-supplied: place license-cleared `.dwg` files in `fixtures/`
(git-ignored; see [`fixtures/README.md`](fixtures/README.md)). Do not commit
customer or confidential drawings.

## Commits

- One logical change per commit; reference the milestone (`M3: ...`).
- Sign off your commits with the Developer Certificate of Origin:

  ```sh
  git commit -s -m "M3: ..."
  ```

  The pre-commit hook runs automatically; if you need to skip it for a WIP
  commit use `LEFTHOOK=0 git commit -s -m "…"`.

  The sign-off (`Signed-off-by: Name <email>`) certifies you have the right to
  submit the change under MIT OR Apache-2.0 and that it was written from the
  public specification without copying copyleft code.

## Reporting bugs and security issues

- Bugs: open an issue with the DWG version (`AC1015` etc.), the failing handle
  if known, and a minimal description (do not attach confidential drawings).
- Security: see [`SECURITY.md`](SECURITY.md) — please do not open a public issue
  for a memory-safety or parsing vulnerability.
