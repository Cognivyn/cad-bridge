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

Emitted to DXF (model space and blocks): `LINE`, `ARC`, `CIRCLE`, `ELLIPSE`,
`LWPOLYLINE`, `POLYLINE`/`VERTEX`/`SEQEND`, `SPLINE`, `TEXT`, `MTEXT`,
`INSERT`, `SOLID`, `HATCH`, `DIMENSION`, `ATTDEF`/`ATTRIB`.

Decoded for handle/owner graph but not yet emitted (see
[`spec-notes.md`](spec-notes.md)):

- plan-1: `VIEWPORT` 4, `LAYOUT` 3, class objects 580.
- plan-2: `VIEWPORT` 6, `LAYOUT` 3, class objects 299.

## Second pass (entity coverage)

After adding `SOLID`/`TRACE`, `3DFACE`, `HATCH`, `DIMENSION` (all variants) and
`ATTRIB`/`ATTDEF`, both drawings decode with **0 decode errors** and still
audit in ezdxf with **0 errors / 0 fixes**:

- plan-1 model space: `LINE` 9,303, `LWPOLYLINE` 1,967, `ARC` 1,710, `MTEXT`
  522, `HATCH` 327, `DIMENSION` 269, `INSERT` 246, `SOLID` 197, `CIRCLE` 182,
  `TEXT` 81, `SPLINE` 61.
- plan-2 model space: `LWPOLYLINE` 1,118, `LINE` 755, `CIRCLE` 553,
  `DIMENSION` 93, `MTEXT` 98, `HATCH` 59, `INSERT` 51, `SOLID` 36, `TEXT` 22,
  `ELLIPSE` 6, `ARC` 2.

## Regression found

Real R2018 files exposed a parsing issue for R2013+ `SPLINE` scenario-1
records: the decoder read a `num_fit_pts` field that ODA spec §20.4.40 defines
only for DXF output, and the scenario selection did not follow the
"Custom knot parameter or no fit data → scenario 1" rule. Fixed in
`crates/cad-bridge-dwg/src/objects.rs::decode_spline`; all splines in both
drawings now decode (129 and 64 respectively).
