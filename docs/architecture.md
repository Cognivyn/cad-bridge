# Architecture

`cad-bridge` is a 5-stage pipeline. Each stage is a separate crate so it can be
tested and fuzzed in isolation, and so the pure-Rust core never depends on a
language binding.

```
        ┌───────────────────────────────────────────────────────────────┐
        │ input: .dwg bytes (R13 … R2018)                               │
        └───────────────────────────────┬───────────────────────────────┘
                                        │
   stage 1  cad-bridge-dwg::container  ▼
        ┌───────────────────────────────────────────────────────────────┐
        │ physical container: header, RS/LZ77 pages, section map        │
        │  R13–R2000: section locator table at 0x19                     │
        │  R2004–R2006: R2004_Header @0x100, system page map            │
        │  R2007–R2018: file header @0x80, pages map @0x480             │
        └───────────────────────────────┬───────────────────────────────┘
                                        │  sections: Header, Classes, Handles, Objects
   stage 2  cad-bridge-dwg::objects     ▼
        ┌───────────────────────────────────────────────────────────────┐
        │ object stream: object map (Handles) → per-object bitstreams   │
        │  common entity header, entity/object decoders (BitReader)     │
        └───────────────────────────────┬───────────────────────────────┘
                                        │
   stage 3  cad-bridge-core             ▼
        ┌───────────────────────────────────────────────────────────────┐
        │ Document DOM: entities, blocks, tables, objects, handles      │
        └───────────────────────────────┬───────────────────────────────┘
                                        │
   stage 4  cad-bridge-core::audit      ▼
        ┌───────────────────────────────────────────────────────────────┐
        │ BRMR: recover orphan owner handles from 350/360 back-refs     │
        │ (abstain when 0 parents or >1 parents)                        │
        └───────────────────────────────┬───────────────────────────────┘
                                        │
   stage 5  cad-bridge-dxf              ▼
        ┌───────────────────────────────────────────────────────────────┐
        │ ASCII DXF: HEADER, CLASSES, TABLES, BLOCKS, ENTITIES, OBJECTS │
        └───────────────────────────────┬───────────────────────────────┘
                                        ▼
                                output: .dxf bytes
```

## Crate dependency graph

```
cad-bridge-core  (no cad-bridge-* dependencies)
   ▲      ▲      ▲
   │      │      └──────────── cad-bridge-dxf
   │      │
   │      ├── cad-bridge-bits ──┐
   │      ├── cad-bridge-rs     ├── cad-bridge-dwg
   │      └── cad-bridge-lz77 ──┘
   │
   └── cad-bridge-cli / -node / -wasm / -python   (bindings, M9/M10)
```

## Low-level codecs

- **`cad-bridge-rs`** — GF(2⁸) Reed-Solomon (ODA spec §5.13). System pages:
  (255,239), 16 parity, polynomial `0x169`. Data pages: (255,251), 4 parity,
  polynomial `0x11d`. Berlekamp-Massey → Chien → Forney. Blocks are interleaved
  by the container layer (§5.13.2).
- **`cad-bridge-lz77`** — two distinct variants: `decompress_r18` (ODA spec
  §4.7 Compression, R2004/R2006 sections) and `decompress_r21` (ODA spec §5.10
  Decompression, R2007+ sections). R21 is **not** a generalization of R18.
- **`cad-bridge-bits`** — MSB-first bitstream reader and the DWG bit-code
  vocabulary with version-dependent widths (ODA spec §2).

## Version is data

`DwgVersion` drives codec widths, section offsets and DXF `ACADVER`. Code
matches on the enumerated version; there is no "R2018 or newer" branch.

| Magic | Version | DXF ACADVER |
|---|---|---|
| `AC1012` | R13 | `AC1012` |
| `AC1014` | R14 | `AC1014` |
| `AC1015` | R2000 | `AC1015` |
| `AC1018` | R2004 | `AC1018` |
| `AC1021` | R2007 | `AC1021` |
| `AC1024` | R2010 | `AC1024` |
| `AC1027` | R2013 | `AC1027` |
| `AC1032` | R2018 | `AC1032` |
