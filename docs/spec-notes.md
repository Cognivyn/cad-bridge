# Specification notes and known limitations

`cad-bridge` is implemented from the **ODA Open Design Specification for .dwg
files** (v5.x) and the **Autodesk DXF Reference**. This file records where the
specification is ambiguous, where real-world files require an interoperability
fix, and where our DXF output intentionally differs from other readers. These
are compatibility observations, not code provenance.

## Specification notes

### Reed–Solomon configurations

ODA spec §5.13 defines two RS configurations over GF(2⁸):

| Config | n | k | parity | primitive polynomial |
|---|---|---|---|---|
| System pages / R2007 file header | 255 | 239 | 16 | `0x169` (`X^8+X^6+X^5+X^3+1`) |
| Data pages | 255 | 251 | 4 | `0x11d` (`X^8+X^4+X^3+X^2+1`) |

Blocks may be interleaved (§5.13.2): with `block_count` blocks, block `i`
occupies positions `i + j * block_count`. The R2007 file header at 0x80 uses
3 interleaved blocks (§5.2); page block counts are derived from the compressed
page size.

### Handle-map page size

ODA spec §5.7 describes the AcDb:Handles pages: each page starts with a 2-byte
big-endian page length that includes its own 2-byte header, followed by UMC
handle deltas and MC offset deltas, then a 2-byte page CRC.

### Object buffer base

Per ODA spec §20.1/§20.2 the object data stream begins right after the MS object
length (and the R2010+ handlestream-size UMC), before the object type field.
The type (`BS` before R2010, `BOT` on R2010+) is read from that stream.

### `DD` (BitDouble With Default)

ODA spec §2.9: `00` = default, `01` = patch the low 4 bytes, `10` = patch 6
bytes (bytes 5 and 6 first, then bytes 0–3), `11` = raw double.

### Handle references

ODA spec §2.13: the reference code is the high nibble of the first byte and
the byte count is the low nibble. Codes `0x6`, `0x8`, `0xA`, `0xC` are offsets
relative to the current object's handle.

### R2004+ `is_xdic_missing`

ODA spec §20.4.1/§20.4.2: on R2004+ the XDIC handle is omitted when the
`is_xdic_missing` bit is set.

### R2010+ container

ODA spec §6/§7: R2010+ uses the R2004 file header, page map, section map and
compression (with the R2007 bit coding). Real R2010/R2013/R2018 files carry the
masked `AcFssFcAJMB` R2004 header, while R2007 uses the Reed-Solomon coded
R2007 header.

### R18 vs R21 compression

The two LZ77 variants differ in opcode layout and literal-run shuffling; they
are implemented separately from ODA spec §4.7 (R18) and §5.10 (R21). Real files
exercise a few edge cases the spec prose leaves open (e.g. final back-references
that fill the output exactly); the decoder accepts them and rejects only
genuinely out-of-bounds reads.

### SPLINE scenario selection (R2013+)

ODA spec §20.4.40: the scenario flag becomes 1 when the knot parameter is
Custom (15) or the spline has no fit data, otherwise 2. Scenario 1 stores
control points and knots; `num_fit_pts` is a DXF-only field there and is not
read from the stream. Real R2018 drawings exercise both scenarios.

### HATCH default gradient colours

ODA spec §20.4.75: R2004+ HATCH records always carry the gradient-fill block,
including the colour count and colour entries. Real drawings store the default
gradient colours (usually 2) even when `is_gradient_fill` is 0; the count is
authoritative and must be consumed regardless of the flag.

### BRMR back-reference sources

BRMR builds its parent map from soft-owner (`350`) and hard-owner (`360`)
lists. `BLOCK_HEADER.inserts` are insert references (DXF group `331`), not owner
links, so they are excluded; `BLOCK_HEADER.entities` (R2004+) and
`DICTIONARY.itemhandles` are included.

## Deliberate output differences (DXF)

1. **Unsupported entity types are skipped.** v1.0 implements `LINE`, `CIRCLE`,
   `ARC`, `LWPOLYLINE`, `POLYLINE` (2D) + `VERTEX`/`SEQEND`, `TEXT`, `MTEXT`,
   `INSERT`, `BLOCK`, `ENDBLK`, `POINT`, `ELLIPSE`, `SPLINE`, `SOLID`, `TRACE`,
   `3DFACE`, `HATCH`, `DIMENSION` (all seven variants), `ATTRIB`, `ATTDEF`,
   plus the `LAYER`, `LTYPE`, `STYLE`, `BLOCK_HEADER`/`BLOCK_RECORD` tables and
   `DICTIONARY` objects. `VIEWPORT`, `LAYOUT`, `LEADER`, `MLINE`, `TOLERANCE`,
   `XLINE`, `RAY`, `REGION`, `3DSOLID`, `BODY`, `MINSERT`, `POLYLINE_3D`,
   `SHAPE` and `OLE2FRAME` are decoded only for their handle/owner graph and
   are not emitted.
2. **Class objects (type >= 500) are not emitted.** The `AcDb:Classes` section
   is not parsed, so custom/proxy objects are unknown; they are skipped in the
   DXF (and dictionary entries pointing to them are omitted to avoid dangling
   handles).
3. **Synthesized table records.** If the source lacks `ByBlock`/`ByLayer`/
   `Continuous` linetypes, layer `0`, style `Standard`, `APPID ACAD`,
   `DIMSTYLE Standard`, or `*Model_Space`/`*Paper_Space` block records, the
   writer synthesizes them with fresh handles so the DXF is self-contained.
4. **Empty `VPORT`, `VIEW`, `UCS` tables.** v1.0 does not decode VPORT/VIEW/UCS
   records, so those tables are written empty (with a `TABLE`/`ENDTAB` shell).
5. **DICTIONARY entries for unemitted objects are omitted** (see 1 and 2).
6. **`INSERT` attributes are not emitted.** `ATTRIB`/`ATTDEF` entities are not
   decoded; an `INSERT` that had attributes is written without group `66`.
7. **Truecolor layers without an ACI** are written with group `420` and a
   neutral ACI `7` in group `62`.
8. **Lineweight** uses the DXF group 370 enum (`-1` ByLayer omitted, `-2`
   ByBlock, `-3` Default).
9. **`330` for objects with no owner after BRMR** is written as `0` and the
   handle is reported in the audit JSON (`missing_owner_handles`); the CLI exits
   `2` in that case.
