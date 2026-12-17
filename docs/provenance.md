# Provenance and licensing

`cad-bridge` is free software, dual-licensed under **MIT OR Apache-2.0** (you
may choose either). It is an independent implementation of the DWG reader and
DXF writer written against the public format specifications:

- **ODA Open Design Specification for .dwg files** (v5.x, Open Design Alliance)
- **Autodesk DXF Reference**

No third-party source code, comments or tables are included in, or translated
into, this repository. The repository history starts at a single clean-room
commit containing this implementation.

## Specification-to-module map

| cad-bridge module | Specification reference |
|---|---|
| `crates/cad-bridge-rs` | ODA spec §5.13 Reed-Solomon encoding: (255,239) system pages with primitive polynomial `0x169`; (255,251) data pages with `0x11d`; §5.13.2 interleaving |
| `crates/cad-bridge-lz77` | ODA spec §4.7 Compression (R18 / R2004 sections); §5.10 Decompression (R21 / R2007+ sections) |
| `crates/cad-bridge-bits` | ODA spec §2: §2.1 3B, §2.2 BITSHORT, §2.3 BITLONG, §2.4 BITLONGLONG, §2.5 BITDOUBLE, §2.6 MODULAR CHARS, §2.7 MODULAR SHORTS, §2.8 Bit Extrusion, §2.9 BitDouble With Default, §2.10 BitThickness, §2.11 CmColor, §2.12 Object type, §2.13 HANDLE REFERENCES |
| `crates/cad-bridge-dwg/src/container.rs` | ODA spec §3.2.6 Section-Locator Records; §4.1 R2004 File Header; §4.2 Section page checksum; §4.3 System section page; §4.4 2004 Section page map; §4.5 2004 Data section map; §4.6 Masked Data Section Page Headers; §4.7 Compression; §5.2 R2007 Meta Data; §5.3 System section page; §5.4 Data section page; §5.13 Reed-Solomon; §6/§7 R2010/R2013 container layout |
| `crates/cad-bridge-dwg/src/objects.rs` | ODA spec §5.7 AcDb:Handles; §5.9 AcDb:Header; §20.1 Common non-entity object format; §20.2 Common entity format; §20.4.1 Common Entity Data; §20.4.2 Common Entity Handle Data; §20.4 prescriptions: TEXT (20.4.3), BLOCK (20.4.6), ENDBLK (20.4.7), SEQEND (20.4.8), INSERT (20.4.9), VERTEX 2D (20.4.11), POLYLINE 2D (20.4.16), ARC (20.4.18), CIRCLE (20.4.20), LINE (20.4.21), POINT (20.4.31), ELLIPSE (20.4.39), SPLINE (20.4.40), DICTIONARY (20.4.44), MTEXT (20.4.46), BLOCK HEADER (20.4.52), LAYER (20.4.54), LTYPE (20.4.58), STYLE |
| `crates/cad-bridge-dxf` | Autodesk DXF Reference (sections, group codes, entity/table records); DWG field mapping per ODA spec §20.4 |
| `crates/cad-bridge-core` | Original work: document DOM, version enum, handles, BRMR audit |

## Original work

Everything below is original to `cad-bridge` and carries the dual license:

- All Rust public APIs, error types and the `Document`/`Object` DOM.
- **BRMR** (Back-Reference Mirror Recovery) — rule design, abstain-on-ambiguous
  policy and implementation (`crates/cad-bridge-core/src/audit.rs`).
- DXF table synthesis and the writer's handle allocation strategy.
- The CLI, tests, fuzz targets and docs.
- The napi-rs / PyO3 / wasm-bindgen binding scaffolds.

## Clean-room contribution rules

1. **Specification only.** Implement from the ODA specification, the Autodesk
   DXF Reference, or your own experiments with license-cleared files.
2. **No copied code.** Do not read, paste, translate or paraphrase third-party
   source code while contributing. If you have, say so in the pull request so
   the change can be re-derived.
3. **Cite the spec.** Put the section number in a comment at the
   implementation (e.g. `// ODA spec §4.7 Compression`).
4. **No invented dependencies.** Verify any new crate/npm/PyPI dependency exists
   and is MIT/Apache-2.0 compatible. The pure-Rust core has zero third-party
   dependencies — keep it that way where practical.
5. **License-cleared test data only.** Put your own license-cleared `.dwg` files
   in `fixtures/` (git-ignored); never commit customer or confidential drawings.
6. **Behavioural notes.** Interoperability notes and limitations are recorded in
   [`docs/spec-notes.md`](spec-notes.md).
