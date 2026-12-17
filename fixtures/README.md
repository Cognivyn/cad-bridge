# Fixtures

Place license-cleared `.dwg` test files in this directory (`fixtures/*.dwg`).
They are git-ignored and not distributed with cad-bridge.

```sh
cp /path/to/your/plan.dwg fixtures/
cargo test --workspace
python -m pytest tests/test_fixtures.py -q
```

Tests that need fixtures skip cleanly when no `fixtures/*.dwg` files are
present. Do not commit customer or confidential drawings, and only add files
whose license permits use in tests under MIT/Apache-2.0.

Supported versions for useful coverage: R13 (`AC1012`), R14 (`AC1014`), R2000
(`AC1015`), R2004 (`AC1018`), R2007 (`AC1021`), R2010 (`AC1024`), R2013
(`AC1027`), R2018 (`AC1032`).
