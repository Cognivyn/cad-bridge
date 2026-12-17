# CLI reference and agent interface

`cad-bridge` (alias `cb`) is a non-interactive, offline command line tool.
It never prompts, never accesses the network and never uploads files.

## Commands

```sh
cad-bridge convert <input.dwg> [--dxf <out.dxf>] [--audit]
cad-bridge audit <input.dwg> [--json]
cad-bridge info <input.dwg> [--json]
cad-bridge --version
cad-bridge --help
```

| Command | Behaviour |
| --- | --- |
| `convert` | Decode `<input.dwg>`, write ASCII DXF to `--dxf <out.dxf>` (or stdout if omitted). With `--audit`, print the JSON BRMR audit report. `--pdf` is unsupported and returns exit code `1`. |
| `audit` | Decode and run BRMR owner-handle recovery, then print the JSON audit report to stdout. |
| `info` | Print container metadata (human-readable). With `--json`, print a single JSON object to stdout. |
| `--version` / `--help` | Print version / usage to stdout and exit `0`. |

## Exit codes

| Code | Meaning |
| --- | --- |
| `0` | Success |
| `1` | Parse error, unknown option/command, or unsupported request (`--pdf`) |
| `2` | Audit failure: `missing_owner_handles` is non-empty |
| `3` | I/O error (cannot read input or write output) |

## stdout / stderr contract

- **stdout** carries data only: DXF bytes from `convert` (without `--dxf`), or
  one JSON document from `info --json` / `audit`.
- **stderr** carries diagnostics (`error: ...`) and, when `convert --audit` is
  run without `--dxf`, the JSON audit report — so stdout remains a valid DXF
  stream. With `--dxf <path>`, `convert --audit` prints the JSON report to
  stdout.
- Output is deterministic for a given input file; no timestamps are embedded.

## JSON output

### `cad-bridge info <file> --json`

```json
{
  "file": "plan.dwg",
  "version": "AC1032",
  "release": "R2018",
  "sections": [
    { "name": "AcDb:Header", "number": 1, "address": 1748864, "size": 951 }
  ],
  "objects": {
    "total": 41326,
    "entities": 38846,
    "tables": 1153,
    "dictionaries": 736,
    "unknown": 591
  }
}
```

- `version` is the DXF `ACADVER` magic (`AC1012`–`AC1032`); `release` is the
  human release name (`R13`–`R2018`).
- `sections` is sorted by logical section id; `address` and `size` are bytes.
- `objects` counts decoded objects by category; `unknown` counts objects whose
  type is not modelled yet.

### `cad-bridge audit <file>` / `cad-bridge convert <file> --dxf out.dxf --audit`

```json
{
  "scanned": 14907,
  "repaired": 14893,
  "abstained_ambiguous": 0,
  "abstained_no_parent": 14,
  "missing_owner_handles": []
}
```

- `scanned`: objects with a missing (`0`) owner handle examined by BRMR.
- `repaired`: owners recovered from exactly one back-reference.
- `abstained_ambiguous` / `abstained_no_parent`: left untouched by the
  abstain-on-ambiguous policy (see [`brmr.md`](brmr.md)).
- `missing_owner_handles`: uppercase hex handles still without an owner after
  BRMR (a literal `0` is written as `330`); non-empty means exit code `2`.
- `repaired + abstained_ambiguous + abstained_no_parent == scanned`.

## Agent usage notes

- Use `cad-bridge info plan.dwg --json` to inspect a file before converting.
- Use `cad-bridge audit plan.dwg --json` to check owner-handle health without
  writing a DXF.
- Use `cad-bridge convert plan.dwg --dxf plan.dxf --audit` for a file-to-file
  conversion with a JSON summary on stdout.
- All errors are prefixed `error:` on stderr and mapped to the exit codes
  above; parse stderr only for human-readable diagnostics, not for control flow.
- Supported input: DWG R13 (AC1012) through R2018 (AC1032), read-only.
  Output: ASCII DXF R12–R2018 with `ACADVER` matching the source DWG.
- Entity coverage and known limitations: [`spec-notes.md`](spec-notes.md) and
  [`README.md`](../README.md).
