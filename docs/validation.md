# Real-world validation

This page records validation of `cad-bridge` against real DWG drawings (not
only synthetic/example files). Results are for the release CLI on the listed
commit.

## Test set

Two real-world residential architectural plans, native R2018 (`AC1032`):

| Drawing | Size | Objects decoded | Decode errors | Convert time |
|---|---|---|---|---|
| `residential-plan-1.dwg` | 1.75 MB | 41,326 | 0 | ~0.33 s |
| `residential-plan-2.dwg` | 2.68 MB | 58,713 | 0 | ~0.36 s |

The files are not redistributed with this repository.

## Results

- `cad-bridge convert <dwg> --dxf <dxf> --audit` exits `0` for both files.
- BRMR reports zero `missing_owner_handles`:
  - plan-1: scanned 14,907, repaired 14,893, abstained (no parent) 14.
  - plan-2: scanned 2,882, repaired 2,868, abstained (no parent) 14.
- Both output DXFs pass `ezdxf.readfile(...).audit()` with **0 errors and 0
  fixes**.
- Layers and block definitions round-trip (plan-1: 84 layers, 107 named blocks;
  plan-2: 21 layers, 21 named blocks).

## Entity coverage observed

Emitted to DXF (model space): `LINE`, `ARC`, `CIRCLE`, `ELLIPSE`, `LWPOLYLINE`,
`POLYLINE`/`VERTEX`/`SEQEND`, `SPLINE`, `TEXT`, `MTEXT`, `INSERT`.

Decoded for handle/owner graph but not yet emitted (see
[`spec-notes.md`](spec-notes.md)):

- plan-1: `SOLID` 1,815, `HATCH` 333, `DIMENSION` 301, `ATTDEF` 7,
  `VIEWPORT` 4, `LAYOUT` 3, class objects 580.
- plan-2: `DIMENSION` 163, `HATCH` 135, `SOLID` 38, `VIEWPORT` 6, `LAYOUT` 3,
  class objects 299.

## Regression found

Real R2018 files exposed a parsing issue for R2013+ `SPLINE` scenario-1
records: the decoder read a `num_fit_pts` field that ODA spec §20.4.40 defines
only for DXF output, and the scenario selection did not follow the
"Custom knot parameter or no fit data → scenario 1" rule. Fixed in
`crates/cad-bridge-dwg/src/objects.rs::decode_spline`; all splines in both
drawings now decode (129 and 64 respectively).
