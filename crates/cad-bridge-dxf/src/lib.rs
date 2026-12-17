// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (C) 2026 Cognivyn Infrasys LLP and contributors
//
// Implemented from the ODA Open Design Specification for .dwg files (v5.x)
// and the Autodesk DXF Reference. See docs/provenance.md.

//! ASCII DXF writer (stage 5) for the `cad-bridge` document DOM.
//!
//! Section order follows the Autodesk DXF Reference: HEADER, TABLES, BLOCKS,
//! ENTITIES, OBJECTS, EOF. Group codes follow the Autodesk DXF Reference
//! (handle 5, owner 330, soft-owner 350, hard-owner 360, subclass 100, layer
//! 8, linetype 6, color 62, lineweight 370, flags 70); the DWG-to-DXF field
//! mapping corresponds to ODA spec §20.4.
//!
//! [`write()`] applies BRMR ([`cad_bridge_core::recover_orphan_owners`]) to a
//! copy of the document before emitting `330` owner handles, so repaired
//! owners are written out. If an owner is still absent after BRMR, `330` is
//! written as `0` and the object handle is reported in
//! [`DxfOutput::missing_owner_handles`].

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use std::collections::HashMap;
use std::fmt::Write as _;

use cad_bridge_core::{
    recover_orphan_owners, Attribute, BlockHeader, BrmrReport, Dictionary, Dimension,
    DimensionKind, Document, DwgVersion, Entity, EntityCommon, Face3D, Hatch, HatchEdge,
    HatchPatternLine, Layer, Ltype, Object, ObjectKind, Polyline2D, Solid, Style, Vec3, Vertex2D,
};

/// DXF writer errors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DxfError {
    /// Document has no version set.
    MissingVersion,
}

impl std::fmt::Display for DxfError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DxfError::MissingVersion => write!(f, "document has no DWG version"),
        }
    }
}

impl std::error::Error for DxfError {}

/// Result of writing a DXF, with audit details.
#[derive(Debug, Clone)]
pub struct DxfOutput {
    /// The ASCII DXF bytes.
    pub bytes: Vec<u8>,
    /// BRMR report from repairing owner handles before writing.
    pub brmr: BrmrReport,
    /// Handles of objects whose `330` owner was still absent after BRMR (a
    /// literal `0` was written).
    pub missing_owner_handles: Vec<u64>,
}

/// Write an ASCII DXF from a document. Applies BRMR to a copy of the
/// document first (plan §5.7).
pub fn write(doc: &Document) -> Result<Vec<u8>, DxfError> {
    Ok(write_with_audit(doc)?.bytes)
}

/// Write an ASCII DXF and return the BRMR report plus any handles whose owner
/// remained absent.
pub fn write_with_audit(doc: &Document) -> Result<DxfOutput, DxfError> {
    let mut work = doc.clone();
    let brmr = recover_orphan_owners(&mut work);
    let mut w = Writer::new(&work)?;
    w.emit_all()?;
    Ok(DxfOutput {
        bytes: w.out.into_bytes(),
        brmr,
        missing_owner_handles: w.missing_owners,
    })
}

/// Convert a DWG lineweight byte to the DXF group 370 lineweight enum
/// (DXF Reference: AcDb::LineWeight values in 1/100 mm).
fn cvt_lweight(value: u8) -> i32 {
    const LWEIGHTS: [i32; 32] = [
        0, 5, 9, 13, 15, 18, 20, 25, 30, 35, 40, 50, 53, 60, 70, 80, 90, 100, 106, 120, 140, 158,
        200, 211, 0, 0, 0, 0, 0, -1, -2, -3,
    ];
    LWEIGHTS[(value as usize) % 32]
}

fn deg(rad: f64) -> f64 {
    rad.to_degrees()
}

fn fnum(v: f64) -> String {
    if v.is_finite() {
        format!("{v}")
    } else {
        "0.0".to_string()
    }
}

fn is_default_extrusion(e: &Vec3) -> bool {
    (e.x - 0.0).abs() < 1e-12 && (e.y - 0.0).abs() < 1e-12 && (e.z - 1.0).abs() < 1e-12
}

struct Writer<'a> {
    doc: &'a Document,
    version: DwgVersion,
    out: String,
    next_handle: u64,
    layers: HashMap<u64, String>,
    ltypes: HashMap<u64, String>,
    styles: HashMap<u64, String>,
    block_names: HashMap<u64, String>,
    by_handle: HashMap<u64, &'a Object>,
    model_space: u64,
    paper_space: u64,
    missing_owners: Vec<u64>,
}

impl<'a> Writer<'a> {
    fn new(doc: &'a Document) -> Result<Self, DxfError> {
        let version = doc.version.ok_or(DxfError::MissingVersion)?;
        let max_handle = doc.objects.iter().map(|o| o.handle).max().unwrap_or(0);
        let mut by_handle = HashMap::new();
        let mut layers = HashMap::new();
        let mut ltypes = HashMap::new();
        let mut styles = HashMap::new();
        let mut block_names = HashMap::new();
        let mut model_space = 0u64;
        let mut paper_space = 0u64;
        for o in &doc.objects {
            by_handle.insert(o.handle, o);
            match &o.kind {
                ObjectKind::Layer(l) => {
                    layers.insert(o.handle, l.name.clone());
                }
                ObjectKind::Ltype(l) => {
                    ltypes.insert(o.handle, l.name.clone());
                }
                ObjectKind::Style(s) => {
                    styles.insert(o.handle, s.name.clone());
                }
                ObjectKind::BlockHeader(bh) => {
                    block_names.insert(o.handle, bh.name.clone());
                    if bh.name.eq_ignore_ascii_case("*model_space") {
                        model_space = o.handle;
                    } else if bh.name.eq_ignore_ascii_case("*paper_space") {
                        paper_space = o.handle;
                    }
                }
                _ => {}
            }
        }
        let mut w = Writer {
            doc,
            version,
            out: String::new(),
            next_handle: max_handle + 1,
            layers,
            ltypes,
            styles,
            block_names,
            by_handle,
            model_space,
            paper_space,
            missing_owners: Vec::new(),
        };
        // Synthesize layout block records if the file lacked them.
        if w.model_space == 0 {
            w.model_space = w.alloc_handle();
        }
        if w.paper_space == 0 {
            w.paper_space = w.alloc_handle();
        }
        Ok(w)
    }

    fn alloc_handle(&mut self) -> u64 {
        let h = self.next_handle;
        self.next_handle += 1;
        h
    }

    fn g(&mut self, code: i32, value: impl std::fmt::Display) {
        let _ = writeln!(self.out, "{code}\n{value}");
    }

    fn g_handle(&mut self, code: i32, h: u64) {
        self.g(code, format!("{h:X}"));
    }

    fn g_f64(&mut self, code: i32, v: f64) {
        self.g(code, fnum(v));
    }

    fn g_point(&mut self, base: i32, p: &Vec3) {
        self.g_f64(base, p.x);
        self.g_f64(base + 10, p.y);
        self.g_f64(base + 20, p.z);
    }

    fn g_extrusion(&mut self, e: &Vec3) {
        if !is_default_extrusion(e) {
            self.g_point(210, e);
        }
    }

    fn g_common_entity(&mut self, handle: u64, owner: u64, common: &EntityCommon, paper: bool) {
        self.g(100, "AcDbEntity");
        let _ = handle;
        if paper {
            self.g(67, 1);
        }
        let layer = common
            .layer
            .and_then(|h| self.layers.get(&h).cloned())
            .unwrap_or_else(|| "0".to_string());
        self.g(8, layer);
        match common.ltype_flags {
            1 => self.g(6, "ByBlock"),
            2 => self.g(6, "Continuous"),
            3 => {
                if let Some(name) = common.ltype.and_then(|h| self.ltypes.get(&h).cloned()) {
                    self.g(6, name);
                }
            }
            _ => {}
        }
        if common.color.index != 256 {
            self.g(62, common.color.index);
        }
        if common.color.rgb & 0x00ff_ffff != 0 && common.color.method == 0xc2 {
            self.g(420, common.color.rgb & 0x00ff_ffff);
        }
        if (common.ltype_scale - 1.0).abs() > 1e-12 {
            self.g_f64(48, common.ltype_scale);
        }
        if common.invisible & 1 != 0 {
            self.g(60, 1);
        }
        if common.lineweight != 29 {
            let lw = cvt_lweight(common.lineweight);
            if lw != -1 {
                self.g(370, lw);
            }
        }
        let _ = owner;
    }

    fn entity_owner(&mut self, obj: &Object, common: &EntityCommon) -> u64 {
        if let Some(h) = obj.owner {
            if h != 0 {
                return h;
            }
        }
        // entmode 1 = paper space, 2 = model space; entmode 0 requires an
        // owner handle, so a missing one is a real orphan (write 330 0).
        let resolved = match common.entmode {
            1 => self.paper_space,
            2 => self.model_space,
            _ => 0,
        };
        if resolved == 0 {
            self.missing_owners.push(obj.handle);
            0
        } else {
            resolved
        }
    }

    fn emit_all(&mut self) -> Result<(), DxfError> {
        self.emit_header();
        self.emit_tables();
        self.emit_blocks();
        self.emit_entities();
        self.emit_objects();
        self.g(0, "EOF");
        Ok(())
    }

    // -----------------------------------------------------------------
    // HEADER
    // -----------------------------------------------------------------

    fn emit_header(&mut self) {
        self.g(0, "SECTION");
        self.g(2, "HEADER");
        self.g(9, "$ACADVER");
        self.g(1, self.version.acadver());
        self.g(9, "$DWGCODEPAGE");
        self.g(3, "ANSI_1252");
        self.g(9, "$INSBASE");
        self.g_f64(10, 0.0);
        self.g_f64(20, 0.0);
        self.g_f64(30, 0.0);
        self.g(9, "$HANDSEED");
        self.g_handle(5, self.next_handle);
        self.g(0, "ENDSEC");
    }

    // -----------------------------------------------------------------
    // TABLES
    // -----------------------------------------------------------------

    fn emit_table_header(&mut self, name: &str, count: usize, handle: u64) {
        self.g(0, "TABLE");
        self.g(2, name);
        self.g_handle(5, handle);
        self.g_handle(330, 0);
        self.g(100, "AcDbSymbolTable");
        self.g(70, count);
    }

    fn emit_tables(&mut self) {
        self.g(0, "SECTION");
        self.g(2, "TABLES");

        // VPORT (empty)
        let h = self.alloc_handle();
        self.emit_table_header("VPORT", 0, h);
        self.g(0, "ENDTAB");

        // LTYPE
        let mut lt_rows: Vec<(u64, String, Option<&Ltype>)> = Vec::new();
        for o in &self.doc.objects {
            if let ObjectKind::Ltype(lt) = &o.kind {
                lt_rows.push((o.handle, lt.name.clone(), Some(lt)));
            }
        }
        for builtin in ["ByBlock", "ByLayer", "Continuous"] {
            if !lt_rows
                .iter()
                .any(|(_, n, _)| n.eq_ignore_ascii_case(builtin))
            {
                let nh = self.alloc_handle();
                lt_rows.push((nh, builtin.to_string(), None));
            }
        }
        let h = self.alloc_handle();
        self.emit_table_header("LTYPE", lt_rows.len(), h);
        for (eh, name, lt) in lt_rows {
            self.g(0, "LTYPE");
            self.g_handle(5, eh);
            self.g_handle(330, h);
            self.g(100, "AcDbSymbolTableRecord");
            self.g(100, "AcDbLinetypeTableRecord");
            self.g(2, &name);
            self.g(70, lt.map(|l| l.flag).unwrap_or(0));
            self.g(3, lt.map(|l| l.description.as_str()).unwrap_or(""));
            self.g(72, lt.map(|l| l.alignment).unwrap_or(65));
            let dashes = lt.map(|l| l.dashes.len()).unwrap_or(0);
            self.g(73, dashes);
            self.g_f64(40, lt.map(|l| l.pattern_len).unwrap_or(0.0));
            if let Some(l) = lt {
                for d in &l.dashes {
                    self.g_f64(49, d.length);
                    self.g(74, d.shape_flag);
                    self.g(75, d.complex_shapecode);
                    if let Some(sh) = d.style {
                        self.g_handle(340, sh);
                    }
                    self.g_f64(46, d.scale);
                    self.g_f64(50, deg(d.rotation));
                    self.g_f64(44, d.x_offset);
                    self.g_f64(45, d.y_offset);
                }
            }
        }
        self.g(0, "ENDTAB");

        // LAYER
        let mut layer_rows: Vec<(u64, String, Option<&Layer>)> = Vec::new();
        for o in &self.doc.objects {
            if let ObjectKind::Layer(l) = &o.kind {
                layer_rows.push((o.handle, l.name.clone(), Some(l)));
            }
        }
        if !layer_rows.iter().any(|(_, n, _)| n == "0") {
            let nh = self.alloc_handle();
            layer_rows.push((nh, "0".to_string(), None));
        }
        let h = self.alloc_handle();
        self.emit_table_header("LAYER", layer_rows.len(), h);
        for (eh, name, layer) in layer_rows {
            self.g(0, "LAYER");
            self.g_handle(5, eh);
            self.g_handle(330, h);
            self.g(100, "AcDbSymbolTableRecord");
            self.g(100, "AcDbLayerTableRecord");
            self.g(2, &name);
            let (flag, color_idx, rgb, ltype_name, plotflag, linewt) = match layer {
                Some(l) => {
                    let mut idx = l.color.index;
                    if l.color.method == 0xc2 && (idx == 0 || idx >= 256) {
                        // Truecolor layer: keep index 7 as neutral ACI while
                        // 420 carries the real colour.
                        idx = 7;
                    }
                    if l.off {
                        idx = -idx.abs();
                    } else {
                        idx = idx.abs();
                    }
                    let lt = l
                        .ltype
                        .and_then(|lh| self.ltypes.get(&lh).cloned())
                        .unwrap_or_else(|| "Continuous".to_string());
                    (
                        l.flag,
                        idx,
                        l.color.rgb & 0x00ff_ffff,
                        lt,
                        l.plotflag,
                        l.linewt,
                    )
                }
                None => (0, 7, 0, "Continuous".to_string(), true, 31),
            };
            self.g(70, flag);
            self.g(62, color_idx);
            if rgb != 0 {
                self.g(420, rgb);
            }
            self.g(6, ltype_name);
            self.g(290, if plotflag { 1 } else { 0 });
            let lw = cvt_lweight(linewt);
            if lw >= 0 {
                self.g(370, lw);
            }
        }
        self.g(0, "ENDTAB");

        // STYLE
        let mut style_rows: Vec<(u64, String, Option<&Style>)> = Vec::new();
        for o in &self.doc.objects {
            if let ObjectKind::Style(s) = &o.kind {
                style_rows.push((o.handle, s.name.clone(), Some(s)));
            }
        }
        if !style_rows.iter().any(|(_, n, _)| n == "Standard") {
            let nh = self.alloc_handle();
            style_rows.push((nh, "Standard".to_string(), None));
        }
        let h = self.alloc_handle();
        self.emit_table_header("STYLE", style_rows.len(), h);
        for (eh, name, style) in style_rows {
            self.g(0, "STYLE");
            self.g_handle(5, eh);
            self.g_handle(330, h);
            self.g(100, "AcDbSymbolTableRecord");
            self.g(100, "AcDbTextStyleTableRecord");
            self.g(2, &name);
            let (flag, text_size, width_factor, oblique, generation, last_height, font, bigfont) =
                match style {
                    Some(s) => (
                        s.flag,
                        s.text_size,
                        s.width_factor,
                        deg(s.oblique_angle),
                        s.generation as i16,
                        s.last_height,
                        s.font_file.as_str(),
                        s.bigfont_file.as_str(),
                    ),
                    None => (0, 0.0, 1.0, 0.0, 0, 0.0, "txt", ""),
                };
            self.g(70, flag);
            self.g_f64(40, text_size);
            self.g_f64(41, width_factor);
            self.g_f64(50, oblique);
            self.g(71, generation);
            self.g_f64(42, last_height);
            self.g(3, font);
            self.g(4, bigfont);
        }
        self.g(0, "ENDTAB");

        // VIEW (empty)
        let h = self.alloc_handle();
        self.emit_table_header("VIEW", 0, h);
        self.g(0, "ENDTAB");

        // UCS (empty)
        let h = self.alloc_handle();
        self.emit_table_header("UCS", 0, h);
        self.g(0, "ENDTAB");

        // APPID
        let h = self.alloc_handle();
        self.emit_table_header("APPID", 1, h);
        let eh = self.alloc_handle();
        self.g(0, "APPID");
        self.g_handle(5, eh);
        self.g_handle(330, h);
        self.g(100, "AcDbSymbolTableRecord");
        self.g(100, "AcDbRegAppTableRecord");
        self.g(2, "ACAD");
        self.g(70, 0);
        self.g(0, "ENDTAB");

        // DIMSTYLE
        let h = self.alloc_handle();
        self.emit_table_header("DIMSTYLE", 1, h);
        let eh = self.alloc_handle();
        self.g(0, "DIMSTYLE");
        self.g_handle(105, eh);
        self.g_handle(330, h);
        self.g(100, "AcDbSymbolTableRecord");
        self.g(100, "AcDbDimStyleTableRecord");
        self.g(2, "Standard");
        self.g(70, 0);
        self.g(0, "ENDTAB");

        // BLOCK_RECORD
        let block_rows = self.block_record_rows();
        let h = self.alloc_handle();
        self.emit_table_header("BLOCK_RECORD", block_rows.len(), h);
        for (bh_handle, name, bh) in block_rows {
            self.g(0, "BLOCK_RECORD");
            self.g_handle(5, bh_handle);
            self.g_handle(330, h);
            self.g(100, "AcDbSymbolTableRecord");
            self.g(100, "AcDbBlockTableRecord");
            self.g(2, &name);
            if let Some(bh) = bh {
                if bh.layout.is_some() {
                    if let Some(lh) = bh.layout {
                        self.g_handle(340, lh);
                    }
                }
                if self.version >= DwgVersion::R2007 {
                    self.g(70, bh.insert_units);
                    self.g(280, if bh.explodable { 1 } else { 0 });
                    self.g(281, bh.block_scaling);
                }
            } else {
                self.g(70, 0);
            }
        }
        self.g(0, "ENDTAB");

        self.g(0, "ENDSEC");
    }

    /// Rows of the BLOCK_RECORD table: decoded block headers plus synthesized
    /// `*Model_Space` / `*Paper_Space` when missing.
    fn block_record_rows(&self) -> Vec<(u64, String, Option<&'a BlockHeader>)> {
        let mut rows = Vec::new();
        for o in &self.doc.objects {
            if let ObjectKind::BlockHeader(bh) = &o.kind {
                rows.push((o.handle, bh.name.clone(), Some(bh)));
            }
        }
        if self.model_space != 0 && !rows.iter().any(|(h, _, _)| *h == self.model_space) {
            rows.insert(0, (self.model_space, "*Model_Space".to_string(), None));
        }
        if self.paper_space != 0 && !rows.iter().any(|(h, _, _)| *h == self.paper_space) {
            rows.insert(1, (self.paper_space, "*Paper_Space".to_string(), None));
        }
        rows
    }

    // -----------------------------------------------------------------
    // BLOCKS
    // -----------------------------------------------------------------

    fn emit_blocks(&mut self) {
        self.g(0, "SECTION");
        self.g(2, "BLOCKS");

        // Build list of (block_header_handle, name, Option<&BlockHeader>)
        let rows = self.block_record_rows();
        for (bh_handle, name, bh) in rows {
            let is_layout = name.eq_ignore_ascii_case("*model_space")
                || name.eq_ignore_ascii_case("*paper_space");
            let block_entity = bh.and_then(|b| b.block_entity);
            let endblk_entity = bh.and_then(|b| b.endblk_entity);
            let (base_pt, flag, xref_pname) = match bh {
                Some(b) => (b.base_pt, b.flag, b.xref_pname.clone()),
                None => (Vec3::default(), 0, String::new()),
            };
            let block_handle = match block_entity {
                Some(h) if self.by_handle.contains_key(&h) => h,
                _ => self.alloc_handle(),
            };
            self.g(0, "BLOCK");
            self.g_handle(5, block_handle);
            self.g_handle(330, bh_handle);
            self.g(100, "AcDbEntity");
            self.g(8, "0");
            self.g(100, "AcDbBlockBegin");
            self.g(2, &name);
            self.g(70, flag);
            self.g_point(10, &base_pt);
            self.g(3, &name);
            if !xref_pname.is_empty() {
                self.g(1, &xref_pname);
            }
            if !is_layout {
                // Entities owned by this block header, in handle-list order
                // when available, else document order.
                let mut ordered: Vec<&'a Object> = Vec::new();
                if let Some(b) = bh {
                    for h in &b.entities {
                        if *h == 0 {
                            continue;
                        }
                        if let Some(o) = self.by_handle.get(h) {
                            if matches!(o.kind, ObjectKind::Entity(_)) {
                                ordered.push(o);
                            }
                        }
                    }
                }
                if ordered.is_empty() {
                    for o in &self.doc.objects {
                        if o.owner == Some(bh_handle) && matches!(o.kind, ObjectKind::Entity(_)) {
                            ordered.push(o);
                        }
                    }
                }
                for o in ordered {
                    self.emit_entity_obj(o, bh_handle, false);
                }
            }
            let endblk_handle = match endblk_entity {
                Some(h) if self.by_handle.contains_key(&h) => h,
                _ => self.alloc_handle(),
            };
            self.g(0, "ENDBLK");
            self.g_handle(5, endblk_handle);
            self.g_handle(330, bh_handle);
            self.g(100, "AcDbEntity");
            self.g(8, "0");
            self.g(100, "AcDbBlockEnd");
        }

        self.g(0, "ENDSEC");
    }

    // -----------------------------------------------------------------
    // ENTITIES
    // -----------------------------------------------------------------

    fn is_layout_owner(&self, owner: u64) -> bool {
        owner == self.model_space || owner == self.paper_space
    }

    fn emit_entities(&mut self) {
        self.g(0, "SECTION");
        self.g(2, "ENTITIES");

        // Collect vertices/seqends that belong to polylines so they are not
        // emitted twice.
        let mut polyline_children: HashMap<u64, Vec<u64>> = HashMap::new();
        for o in &self.doc.objects {
            if let ObjectKind::Entity(Entity::Polyline2D(p)) = &o.kind {
                let mut children = Vec::new();
                if !p.vertex.is_empty() {
                    children.extend(p.vertex.iter().copied());
                } else {
                    for c in &self.doc.objects {
                        if c.owner == Some(o.handle)
                            && matches!(
                                c.kind,
                                ObjectKind::Entity(Entity::Vertex2D(_))
                                    | ObjectKind::Entity(Entity::SeqEnd(_))
                            )
                        {
                            children.push(c.handle);
                        }
                    }
                }
                if let Some(seq) = p.seqend {
                    if !children.contains(&seq) {
                        children.push(seq);
                    }
                }
                polyline_children.insert(o.handle, children);
            }
        }
        let child_set: std::collections::HashSet<u64> = polyline_children
            .values()
            .flat_map(|v| v.iter().copied())
            .collect();

        let objects: Vec<&'a Object> = self.doc.objects.iter().collect();
        for o in objects {
            if !matches!(o.kind, ObjectKind::Entity(_)) {
                continue;
            }
            if child_set.contains(&o.handle) {
                continue;
            }
            if matches!(
                o.kind,
                ObjectKind::Entity(Entity::Block(_)) | ObjectKind::Entity(Entity::EndBlk(_))
            ) {
                continue; // emitted in BLOCKS
            }
            // Polyline: emit header, vertices, seqend.
            if let ObjectKind::Entity(Entity::Polyline2D(p)) = &o.kind {
                let owner = self.entity_owner(o, &p.common);
                if !self.is_layout_owner(owner) && owner != 0 {
                    continue; // inside a block, emitted in BLOCKS
                }
                let paper = owner == self.paper_space;
                self.emit_polyline(o.handle, p, owner, paper);
                if let Some(children) = polyline_children.get(&o.handle).cloned() {
                    for ch in children {
                        let Some(cobj) = self.by_handle.get(&ch).copied() else {
                            continue;
                        };
                        match &cobj.kind {
                            ObjectKind::Entity(Entity::Vertex2D(v)) => {
                                let v = v.clone();
                                self.emit_vertex(cobj.handle, &v, o.handle);
                            }
                            ObjectKind::Entity(Entity::SeqEnd(_)) => {
                                self.g(0, "SEQEND");
                                self.g_handle(5, cobj.handle);
                                self.g_handle(330, o.handle);
                                self.g(100, "AcDbEntity");
                                self.g(8, "0");
                            }
                            _ => {}
                        }
                    }
                }
                continue;
            }
            // Normal entity: only model/paper space entities go in ENTITIES.
            let common = match &o.kind {
                ObjectKind::Entity(e) => e.common(),
                _ => continue,
            };
            let owner = self.entity_owner(o, common);
            if owner != self.model_space && owner != self.paper_space {
                if owner == 0 {
                    // orphan: still emit in ENTITIES with 330 0 (recorded).
                } else {
                    continue; // block-owned entity
                }
            }
            let paper = owner == self.paper_space || common.entmode == 1;
            self.emit_entity_obj(o, owner, paper);
        }

        self.g(0, "ENDSEC");
    }

    fn emit_polyline(&mut self, handle: u64, p: &Polyline2D, owner: u64, paper: bool) {
        self.g(0, "POLYLINE");
        self.g_handle(5, handle);
        self.g_handle(330, owner);
        self.g_common_entity(handle, owner, &p.common, paper);
        self.g(100, "AcDb2dPolyline");
        self.g(66, 1);
        self.g(70, p.flag);
        self.g(75, p.curve_type);
        if p.start_width != 0.0 || p.end_width != 0.0 {
            self.g_f64(40, p.start_width);
            self.g_f64(41, p.end_width);
        }
        if p.thickness != 0.0 {
            self.g_f64(39, p.thickness);
        }
        self.g_f64(10, 0.0);
        self.g_f64(20, 0.0);
        self.g_f64(30, p.elevation);
        self.g_extrusion(&p.extrusion);
    }

    fn emit_vertex(&mut self, handle: u64, v: &Vertex2D, owner: u64) {
        self.g(0, "VERTEX");
        self.g_handle(5, handle);
        self.g_handle(330, owner);
        self.g_common_entity(handle, owner, &v.common, false);
        self.g(100, "AcDbVertex");
        self.g(100, "AcDb2dVertex");
        self.g_point(10, &v.point);
        if v.start_width != 0.0 || v.end_width != 0.0 {
            self.g_f64(40, v.start_width);
            self.g_f64(41, v.end_width);
        }
        if v.bulge != 0.0 {
            self.g_f64(42, v.bulge);
        }
        if v.flag != 0 {
            self.g(70, v.flag);
        }
        if v.tangent_dir != 0.0 {
            self.g_f64(50, deg(v.tangent_dir));
        }
    }

    fn emit_entity_obj(&mut self, o: &'a Object, owner: u64, paper: bool) {
        let handle = o.handle;
        let ObjectKind::Entity(entity) = &o.kind else {
            return;
        };
        let common = entity.common();
        match entity {
            Entity::Line(e) => {
                self.begin_entity("LINE", handle, owner, common, paper);
                self.g(100, "AcDbLine");
                self.g_point(10, &e.start);
                self.g_point(11, &e.end);
                if e.thickness != 0.0 {
                    self.g_f64(39, e.thickness);
                }
                self.g_extrusion(&e.extrusion);
            }
            Entity::Circle(e) => {
                self.begin_entity("CIRCLE", handle, owner, common, paper);
                self.g(100, "AcDbCircle");
                self.g_point(10, &e.center);
                self.g_f64(40, e.radius);
                if e.thickness != 0.0 {
                    self.g_f64(39, e.thickness);
                }
                self.g_extrusion(&e.extrusion);
            }
            Entity::Arc(e) => {
                self.begin_entity("ARC", handle, owner, common, paper);
                self.g(100, "AcDbCircle");
                self.g_point(10, &e.center);
                self.g_f64(40, e.radius);
                if e.thickness != 0.0 {
                    self.g_f64(39, e.thickness);
                }
                self.g_extrusion(&e.extrusion);
                self.g(100, "AcDbArc");
                self.g_f64(50, deg(e.start_angle));
                self.g_f64(51, deg(e.end_angle));
            }
            Entity::Point(e) => {
                self.begin_entity("POINT", handle, owner, common, paper);
                self.g(100, "AcDbPoint");
                self.g_f64(10, e.x);
                self.g_f64(20, e.y);
                self.g_f64(30, e.z);
                if e.thickness != 0.0 {
                    self.g_f64(39, e.thickness);
                }
                self.g_extrusion(&e.extrusion);
                if e.x_ang != 0.0 {
                    self.g_f64(50, deg(e.x_ang));
                }
            }
            Entity::Ellipse(e) => {
                self.begin_entity("ELLIPSE", handle, owner, common, paper);
                self.g(100, "AcDbEllipse");
                self.g_point(10, &e.center);
                self.g_point(11, &e.sm_axis);
                self.g_extrusion(&e.extrusion);
                self.g_f64(40, e.axis_ratio);
                self.g_f64(41, e.start_angle);
                self.g_f64(42, e.end_angle);
            }
            Entity::LwPolyline(e) => {
                self.begin_entity("LWPOLYLINE", handle, owner, common, paper);
                self.g(100, "AcDbPolyline");
                self.g(90, e.points.len());
                let mut flag = 0i32;
                if e.flag & 512 != 0 {
                    flag |= 1;
                }
                if e.flag & 256 != 0 {
                    flag |= 128;
                }
                self.g(70, flag);
                self.g_f64(43, e.const_width);
                if e.elevation != 0.0 {
                    self.g_f64(38, e.elevation);
                }
                if e.thickness != 0.0 {
                    self.g_f64(39, e.thickness);
                }
                for (i, pt) in e.points.iter().enumerate() {
                    self.g_f64(10, pt[0]);
                    self.g_f64(20, pt[1]);
                    if i < e.widths.len() && (e.widths[i][0] != 0.0 || e.widths[i][1] != 0.0) {
                        self.g_f64(40, e.widths[i][0]);
                        self.g_f64(41, e.widths[i][1]);
                    }
                    if i < e.bulges.len() && e.bulges[i] != 0.0 {
                        self.g_f64(42, e.bulges[i]);
                    }
                    if i < e.vertexids.len() {
                        self.g(91, e.vertexids[i]);
                    }
                }
                self.g_extrusion(&e.extrusion);
            }
            Entity::Vertex2D(_) => {
                // Standalone vertex (not owned by a polyline): emit as is.
                let v = match entity {
                    Entity::Vertex2D(v) => v,
                    _ => unreachable!(),
                };
                self.emit_vertex(handle, v, owner);
            }
            Entity::Text(e) => {
                self.begin_entity("TEXT", handle, owner, common, paper);
                self.g(100, "AcDbText");
                self.g_f64(10, e.ins_pt.x);
                self.g_f64(20, e.ins_pt.y);
                self.g_f64(30, e.elevation);
                self.g_f64(40, e.height);
                self.g(1, &e.text_value);
                if e.rotation != 0.0 {
                    self.g_f64(50, deg(e.rotation));
                }
                if (e.width_factor - 1.0).abs() > 1e-12 {
                    self.g_f64(41, e.width_factor);
                }
                if e.oblique_angle != 0.0 {
                    self.g_f64(51, deg(e.oblique_angle));
                }
                let style = e
                    .style
                    .and_then(|h| self.styles.get(&h).cloned())
                    .unwrap_or_else(|| "Standard".to_string());
                self.g(7, style);
                if e.generation != 0 {
                    self.g(71, e.generation);
                }
                if e.horiz_alignment != 0 {
                    self.g(72, e.horiz_alignment);
                }
                if e.alignment_pt.x != e.ins_pt.x || e.alignment_pt.y != e.ins_pt.y {
                    self.g_f64(11, e.alignment_pt.x);
                    self.g_f64(21, e.alignment_pt.y);
                    self.g_f64(31, e.elevation);
                }
                self.g(100, "AcDbText");
                if e.vert_alignment != 0 {
                    self.g(73, e.vert_alignment);
                }
                if e.thickness != 0.0 {
                    self.g_f64(39, e.thickness);
                }
                self.g_extrusion(&e.extrusion);
            }
            Entity::MText(e) => {
                self.begin_entity("MTEXT", handle, owner, common, paper);
                self.g(100, "AcDbMText");
                self.g_point(10, &e.ins_pt);
                self.g_f64(40, e.text_height);
                self.g_f64(41, e.rect_width);
                if self.version >= DwgVersion::R2007 && e.rect_height != 0.0 {
                    self.g_f64(46, e.rect_height);
                }
                self.g(71, e.attachment);
                self.g(72, e.flow_dir);
                self.g(1, &e.text);
                let style = e
                    .style
                    .and_then(|h| self.styles.get(&h).cloned())
                    .unwrap_or_else(|| "Standard".to_string());
                self.g(7, style);
                self.g_extrusion(&e.extrusion);
                if e.x_axis_dir.x != 0.0 || e.x_axis_dir.y != 0.0 || e.x_axis_dir.z != 0.0 {
                    self.g_point(11, &e.x_axis_dir);
                }
                if e.linespace_style != 0 {
                    self.g(73, e.linespace_style);
                }
                if (e.linespace_factor - 1.0).abs() > 1e-12 {
                    self.g_f64(44, e.linespace_factor);
                }
                if e.bg_fill_flag != 0 {
                    self.g(90, e.bg_fill_flag);
                    self.g_f64(45, e.bg_fill_scale);
                    self.g(63, e.bg_fill_color.index);
                    self.g(441, e.bg_fill_trans);
                }
            }
            Entity::Insert(e) => {
                self.begin_entity("INSERT", handle, owner, common, paper);
                self.g(100, "AcDbBlockReference");
                let block_name = e
                    .block_header
                    .and_then(|h| self.block_names.get(&h).cloned())
                    .unwrap_or_default();
                self.g(2, &block_name);
                self.g_point(10, &e.ins_pt);
                if (e.scale.x - 1.0).abs() > 1e-12
                    || (e.scale.y - 1.0).abs() > 1e-12
                    || (e.scale.z - 1.0).abs() > 1e-12
                {
                    self.g_f64(41, e.scale.x);
                    self.g_f64(42, e.scale.y);
                    self.g_f64(43, e.scale.z);
                }
                if e.rotation != 0.0 {
                    self.g_f64(50, deg(e.rotation));
                }
                self.g_extrusion(&e.extrusion);
            }
            Entity::Solid(e) => {
                self.emit_solid("SOLID", handle, owner, common, paper, e);
            }
            Entity::Trace(e) => {
                self.emit_solid("TRACE", handle, owner, common, paper, e);
            }
            Entity::Face3D(e) => {
                self.emit_face3d(handle, owner, common, paper, e);
            }
            Entity::Dimension(e) => {
                self.emit_dimension(handle, owner, common, paper, e);
            }
            Entity::Hatch(e) => {
                self.emit_hatch(handle, owner, common, paper, e);
            }
            Entity::Attribute(e) => {
                self.emit_attribute(handle, owner, common, paper, e);
            }
            Entity::Block(_) | Entity::EndBlk(_) | Entity::SeqEnd(_) => {}
            Entity::Polyline2D(_) => {}
            Entity::Spline(e) => {
                self.begin_entity("SPLINE", handle, owner, common, paper);
                self.g(100, "AcDbSpline");
                self.g_f64(210, 0.0);
                self.g_f64(220, 0.0);
                self.g_f64(230, 1.0);
                let mut flag = 8i32; // planar
                if e.closed {
                    flag |= 1;
                }
                if e.periodic {
                    flag |= 2;
                }
                if e.rational {
                    flag |= 4;
                }
                if e.weighted {
                    flag |= 16;
                }
                self.g(70, flag);
                self.g(71, e.degree);
                self.g(72, e.knots.len());
                self.g(73, e.ctrl_pts.len());
                self.g(74, e.fit_pts.len());
                self.g_f64(42, e.knot_tol);
                self.g_f64(43, e.ctrl_tol);
                self.g_f64(44, e.fit_tol);
                for k in &e.knots {
                    self.g_f64(40, *k);
                }
                if e.weighted {
                    for p in &e.ctrl_pts {
                        self.g_f64(41, p[3]);
                    }
                }
                for p in &e.ctrl_pts {
                    self.g_f64(10, p[0]);
                    self.g_f64(20, p[1]);
                    self.g_f64(30, p[2]);
                }
                for p in &e.fit_pts {
                    self.g_point(11, p);
                }
                if e.beg_tan_vec.x != 0.0 || e.beg_tan_vec.y != 0.0 || e.beg_tan_vec.z != 0.0 {
                    self.g_point(12, &e.beg_tan_vec);
                }
                if e.end_tan_vec.x != 0.0 || e.end_tan_vec.y != 0.0 || e.end_tan_vec.z != 0.0 {
                    self.g_point(13, &e.end_tan_vec);
                }
            }
        }
    }

    fn emit_solid(
        &mut self,
        name: &str,
        handle: u64,
        owner: u64,
        common: &EntityCommon,
        paper: bool,
        e: &Solid,
    ) {
        self.begin_entity(name, handle, owner, common, paper);
        self.g(100, "AcDbTrace");
        for (i, c) in e.corners.iter().enumerate() {
            let base = 10 + i as i32;
            self.g_f64(base, c[0]);
            self.g_f64(base + 10, c[1]);
            self.g_f64(base + 20, e.elevation);
        }
        if e.thickness != 0.0 {
            self.g_f64(39, e.thickness);
        }
        self.g_extrusion(&e.extrusion);
    }

    fn emit_face3d(
        &mut self,
        handle: u64,
        owner: u64,
        common: &EntityCommon,
        paper: bool,
        e: &Face3D,
    ) {
        self.begin_entity("3DFACE", handle, owner, common, paper);
        self.g(100, "AcDbFace");
        for (i, c) in e.corners.iter().enumerate() {
            self.g_point(10 + i as i32, c);
        }
        if e.invis_flags != 0 {
            self.g(70, e.invis_flags);
        }
    }

    fn emit_dimension(
        &mut self,
        handle: u64,
        owner: u64,
        common: &EntityCommon,
        paper: bool,
        e: &Dimension,
    ) {
        self.begin_entity("DIMENSION", handle, owner, common, paper);
        self.g(100, "AcDbDimension");
        if let Some(bh) = e.block {
            if let Some(name) = self.block_names.get(&bh).cloned() {
                self.g(2, name);
            }
        }
        let def_pt = match &e.kind {
            DimensionKind::Ordinate { def_pt, .. } => *def_pt,
            DimensionKind::Linear { def_pt, .. } => *def_pt,
            DimensionKind::Aligned { def_pt, .. } => *def_pt,
            DimensionKind::Angular3Pt { def_pt, .. } => *def_pt,
            DimensionKind::Angular2Ln { def_pt, .. } => *def_pt,
            DimensionKind::Radius { def_pt, .. } => *def_pt,
            DimensionKind::Diameter { def_pt, .. } => *def_pt,
        };
        self.g_point(10, &def_pt);
        self.g_f64(11, e.text_midpt[0]);
        self.g_f64(21, e.text_midpt[1]);
        self.g_f64(31, e.elevation);
        self.g(70, e.dim_type);
        if e.attachment != 0 {
            self.g(71, e.attachment);
        }
        if e.lspace_style != 0 {
            self.g(72, e.lspace_style);
        }
        if (e.lspace_factor - 1.0).abs() > 1e-12 {
            self.g_f64(41, e.lspace_factor);
        }
        if e.act_measurement != 0.0 {
            self.g_f64(42, e.act_measurement);
        }
        if !e.user_text.is_empty() {
            self.g(1, &e.user_text);
        }
        if e.text_rotation != 0.0 {
            self.g_f64(53, deg(e.text_rotation));
        }
        if e.horiz_dir != 0.0 {
            self.g_f64(51, deg(e.horiz_dir));
        }
        if e.ins_rotation != 0.0 {
            self.g_f64(54, deg(e.ins_rotation));
        }
        self.g_extrusion(&e.extrusion);
        match &e.kind {
            DimensionKind::Ordinate {
                feature_location_pt,
                leader_endpt,
                ..
            } => {
                self.g(100, "AcDbOrdinateDimension");
                self.g_point(13, feature_location_pt);
                self.g_point(14, leader_endpt);
            }
            DimensionKind::Linear {
                xline1_pt,
                xline2_pt,
                dim_rotation,
                oblique_angle,
                ..
            } => {
                self.g(100, "AcDbAlignedDimension");
                self.g_point(13, xline1_pt);
                self.g_point(14, xline2_pt);
                if *oblique_angle != 0.0 {
                    self.g_f64(52, deg(*oblique_angle));
                }
                self.g(100, "AcDbRotatedDimension");
                if *dim_rotation != 0.0 {
                    self.g_f64(50, deg(*dim_rotation));
                }
            }
            DimensionKind::Aligned {
                xline1_pt,
                xline2_pt,
                oblique_angle,
                ..
            } => {
                self.g(100, "AcDbAlignedDimension");
                self.g_point(13, xline1_pt);
                self.g_point(14, xline2_pt);
                if *oblique_angle != 0.0 {
                    self.g_f64(50, deg(*oblique_angle));
                }
            }
            DimensionKind::Angular3Pt {
                xline1_pt,
                xline2_pt,
                center_pt,
                ..
            } => {
                self.g(100, "AcDb3PointAngularDimension");
                self.g_point(13, xline1_pt);
                self.g_point(14, xline2_pt);
                self.g_point(15, center_pt);
            }
            DimensionKind::Angular2Ln {
                xline1start_pt,
                xline1end_pt,
                xline2start_pt,
                xline2end_pt,
                ..
            } => {
                self.g(100, "AcDb2LineAngularDimension");
                self.g_point(13, xline1start_pt);
                self.g_point(14, xline1end_pt);
                self.g_point(15, xline2start_pt);
                self.g_f64(16, xline2end_pt[0]);
                self.g_f64(26, xline2end_pt[1]);
            }
            DimensionKind::Radius {
                first_arc_pt,
                leader_len,
                ..
            } => {
                self.g(100, "AcDbRadialDimension");
                self.g_point(15, first_arc_pt);
                self.g_f64(40, *leader_len);
            }
            DimensionKind::Diameter {
                first_arc_pt,
                leader_len,
                ..
            } => {
                self.g(100, "AcDbDiametricDimension");
                self.g_point(15, first_arc_pt);
                self.g_f64(40, *leader_len);
            }
        }
    }

    fn emit_hatch(
        &mut self,
        handle: u64,
        owner: u64,
        common: &EntityCommon,
        paper: bool,
        e: &Hatch,
    ) {
        self.begin_entity("HATCH", handle, owner, common, paper);
        self.g(100, "AcDbHatch");
        self.g_f64(10, 0.0);
        self.g_f64(20, 0.0);
        self.g_f64(30, e.elevation);
        self.g_extrusion(&e.extrusion);
        if !e.name.is_empty() {
            self.g(2, &e.name);
        } else if e.solid_fill {
            self.g(2, "SOLID");
        }
        self.g(70, if e.solid_fill { 1 } else { 0 });
        self.g(71, if e.associative { 1 } else { 0 });
        self.g(91, e.paths.len());
        for path in &e.paths {
            self.g(92, path.flag);
            if path.flag & 2 == 0 {
                self.g(93, path.edges.len());
                for edge in &path.edges {
                    match edge {
                        HatchEdge::Line { start, end } => {
                            self.g(72, 1);
                            self.g_f64(10, start[0]);
                            self.g_f64(20, start[1]);
                            self.g_f64(11, end[0]);
                            self.g_f64(21, end[1]);
                        }
                        HatchEdge::Arc {
                            center,
                            radius,
                            start_angle,
                            end_angle,
                            ccw,
                        } => {
                            self.g(72, 2);
                            self.g_f64(10, center[0]);
                            self.g_f64(20, center[1]);
                            self.g_f64(40, *radius);
                            self.g_f64(50, deg(*start_angle));
                            self.g_f64(51, deg(*end_angle));
                            self.g(73, if *ccw { 1 } else { 0 });
                        }
                        HatchEdge::Ellipse {
                            center,
                            endpoint,
                            ratio,
                            start_angle,
                            end_angle,
                            ccw,
                        } => {
                            self.g(72, 3);
                            self.g_f64(10, center[0]);
                            self.g_f64(20, center[1]);
                            self.g_f64(11, endpoint[0]);
                            self.g_f64(21, endpoint[1]);
                            self.g_f64(40, *ratio);
                            self.g_f64(50, deg(*start_angle));
                            self.g_f64(51, deg(*end_angle));
                            self.g(73, if *ccw { 1 } else { 0 });
                        }
                        HatchEdge::Spline {
                            degree,
                            rational,
                            periodic,
                            knots,
                            control_points,
                            fit_points,
                            start_tangent,
                            end_tangent,
                        } => {
                            self.g(72, 4);
                            self.g(94, *degree);
                            self.g(73, if *rational { 1 } else { 0 });
                            self.g(74, if *periodic { 1 } else { 0 });
                            self.g(95, knots.len());
                            self.g(96, control_points.len());
                            for k in knots {
                                self.g_f64(40, *k);
                            }
                            for (pt, w) in control_points {
                                self.g_f64(10, pt[0]);
                                self.g_f64(20, pt[1]);
                                if let Some(weight) = w {
                                    self.g_f64(42, *weight);
                                }
                            }
                            self.g(97, fit_points.len());
                            for pt in fit_points {
                                self.g_f64(11, pt[0]);
                                self.g_f64(21, pt[1]);
                            }
                            if let (Some(st), Some(et)) = (start_tangent, end_tangent) {
                                self.g_f64(12, st[0]);
                                self.g_f64(22, st[1]);
                                self.g_f64(13, et[0]);
                                self.g_f64(23, et[1]);
                            }
                        }
                    }
                }
            } else {
                self.g(72, if path.bulges_present { 1 } else { 0 });
                self.g(73, if path.closed { 1 } else { 0 });
                self.g(93, path.polyline.len());
                for (pt, bulge) in &path.polyline {
                    self.g_f64(10, pt[0]);
                    self.g_f64(20, pt[1]);
                    if let Some(b) = bulge {
                        self.g_f64(42, *b);
                    }
                }
            }
            self.g(97, path.boundary_handles.len());
            for h in &path.boundary_handles {
                if *h != 0 {
                    self.g_handle(330, *h);
                }
            }
        }
        self.g(75, e.style);
        self.g(76, e.pattern_type);
        if !e.solid_fill {
            self.g_f64(52, deg(e.angle));
            self.g_f64(41, e.scale_spacing);
            self.g(77, if e.double_flag { 1 } else { 0 });
            self.g(78, e.pattern_lines.len());
            for line in &e.pattern_lines {
                self.emit_hatch_pattern_line(line);
            }
        }
        if e.pixel_size != 0.0 {
            self.g_f64(47, e.pixel_size);
        }
        self.g(98, e.seed_points.len());
        for pt in &e.seed_points {
            self.g_f64(10, pt[0]);
            self.g_f64(20, pt[1]);
        }
    }

    fn emit_hatch_pattern_line(&mut self, line: &HatchPatternLine) {
        self.g_f64(53, deg(line.angle));
        self.g_f64(43, line.base[0]);
        self.g_f64(44, line.base[1]);
        self.g_f64(45, line.offset[0]);
        self.g_f64(46, line.offset[1]);
        self.g(79, line.dashes.len());
        for d in &line.dashes {
            self.g_f64(49, *d);
        }
    }

    fn emit_attribute(
        &mut self,
        handle: u64,
        owner: u64,
        common: &EntityCommon,
        paper: bool,
        e: &Attribute,
    ) {
        let name = if e.is_attdef { "ATTDEF" } else { "ATTRIB" };
        self.begin_entity(name, handle, owner, common, paper);
        self.g(100, "AcDbText");
        self.g_f64(10, e.ins_pt.x);
        self.g_f64(20, e.ins_pt.y);
        self.g_f64(30, e.elevation);
        self.g_f64(40, e.height);
        self.g(1, &e.text_value);
        if e.rotation != 0.0 {
            self.g_f64(50, deg(e.rotation));
        }
        if (e.width_factor - 1.0).abs() > 1e-12 {
            self.g_f64(41, e.width_factor);
        }
        if e.oblique_angle != 0.0 {
            self.g_f64(51, deg(e.oblique_angle));
        }
        let style = e
            .style
            .and_then(|h| self.styles.get(&h).cloned())
            .unwrap_or_else(|| "Standard".to_string());
        self.g(7, style);
        if e.generation != 0 {
            self.g(71, e.generation);
        }
        if e.horiz_alignment != 0 {
            self.g(72, e.horiz_alignment);
        }
        if e.alignment_pt.x != e.ins_pt.x || e.alignment_pt.y != e.ins_pt.y {
            self.g_f64(11, e.alignment_pt.x);
            self.g_f64(21, e.alignment_pt.y);
            self.g_f64(31, e.elevation);
        }
        if e.thickness != 0.0 {
            self.g_f64(39, e.thickness);
        }
        self.g_extrusion(&e.extrusion);
        if e.is_attdef {
            self.g(100, "AcDbAttributeDefinition");
            if !e.prompt.is_empty() {
                self.g(3, &e.prompt);
            }
        } else {
            self.g(100, "AcDbAttribute");
        }
        self.g(2, &e.tag);
        self.g(70, e.flags);
        if e.field_length != 0 {
            self.g(73, e.field_length);
        }
        if e.vert_alignment != 0 {
            self.g(74, e.vert_alignment);
        }
        if e.is_locked {
            self.g(280, 1);
        }
        if e.lock_position {
            self.g(280, 1);
        }
    }

    fn begin_entity(
        &mut self,
        name: &str,
        handle: u64,
        owner: u64,
        common: &EntityCommon,
        paper: bool,
    ) {
        self.g(0, name);
        self.g_handle(5, handle);
        self.g_handle(330, owner);
        self.g_common_entity(handle, owner, common, paper);
    }

    // -----------------------------------------------------------------
    // OBJECTS
    // -----------------------------------------------------------------

    fn emit_objects(&mut self) {
        self.g(0, "SECTION");
        self.g(2, "OBJECTS");
        for o in &self.doc.objects {
            if let ObjectKind::Dictionary(d) = &o.kind {
                self.emit_dictionary(o, d);
            }
        }
        self.g(0, "ENDSEC");
    }

    fn emit_dictionary(&mut self, o: &Object, d: &Dictionary) {
        self.g(0, "DICTIONARY");
        self.g_handle(5, o.handle);
        // DICTIONARY owner: the root named-object dictionary legitimately has
        // no owner (DXF 330 = 0), so this is not an audit failure.
        match o.owner {
            Some(h) if h != 0 => self.g_handle(330, h),
            _ => self.g(330, "0"),
        }
        self.g(100, "AcDbDictionary");
        if d.is_hardowner != 0 {
            self.g(280, d.is_hardowner);
        }
        if d.cloning != 0 {
            self.g(281, d.cloning);
        }
        let hard = d.is_hardowner & 1 != 0;
        for (i, text) in d.texts.iter().enumerate() {
            let Some(h) = d.itemhandles.get(i).copied().filter(|h| *h != 0) else {
                continue;
            };
            // Only reference objects that this writer actually emits;
            // unsupported class objects (>= 500) are not in the DXF.
            let emitted = self
                .by_handle
                .get(&h)
                .map(|o| {
                    matches!(
                        o.kind,
                        ObjectKind::Entity(_)
                            | ObjectKind::Dictionary(_)
                            | ObjectKind::Layer(_)
                            | ObjectKind::Ltype(_)
                            | ObjectKind::Style(_)
                            | ObjectKind::BlockHeader(_)
                    )
                })
                .unwrap_or(false);
            if !emitted {
                continue;
            }
            self.g(3, text);
            self.g_handle(if hard { 360 } else { 350 }, h);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cad_bridge_core::{Document, DwgVersion, EntityCommon, Line, Object, ObjectKind, Vec3};

    fn line_obj(handle: u64, owner: Option<u64>, layer: Option<u64>) -> Object {
        Object {
            handle,
            owner,
            back_refs: Vec::new(),
            kind: ObjectKind::Entity(Entity::Line(Line {
                common: EntityCommon {
                    layer,
                    color: cad_bridge_core::CmColor {
                        index: 7,
                        ..Default::default()
                    },
                    ..Default::default()
                },
                start: Vec3::new(0.0, 0.0, 0.0),
                end: Vec3::new(10.0, 5.0, 0.0),
                thickness: 0.0,
                extrusion: Vec3::new(0.0, 0.0, 1.0),
            })),
        }
    }

    #[test]
    fn line_group_code_snapshot() {
        let mut doc = Document::new(DwgVersion::R2000);
        doc.objects = vec![
            Object {
                handle: 0x10,
                owner: Some(0),
                back_refs: vec![0x20],
                kind: ObjectKind::BlockHeader(cad_bridge_core::BlockHeader {
                    name: "*Model_Space".into(),
                    flag: 0,
                    base_pt: Vec3::default(),
                    xref_pname: String::new(),
                    num_inserts: 0,
                    description: String::new(),
                    insert_units: 0,
                    explodable: false,
                    block_scaling: 0,
                    block_entity: None,
                    entities: vec![0x20],
                    endblk_entity: None,
                    inserts: Vec::new(),
                    layout: None,
                    anonymous: false,
                    hasattrs: false,
                    blkisxref: false,
                    xrefoverlaid: false,
                    xref_loaded: false,
                }),
            },
            line_obj(0x20, None, None),
        ];
        let out = write_with_audit(&doc).unwrap();
        let text = String::from_utf8(out.bytes).unwrap();
        // BRMR repairs the missing owner to *Model_Space (0x10).
        assert_eq!(out.brmr.repaired, 1);
        assert!(text.contains("0\nLINE\n5\n20\n330\n10\n100\nAcDbEntity\n8\n0\n62\n7\n100\nAcDbLine\n10\n0\n20\n0\n30\n0\n11\n10\n21\n5\n31\n0\n"));
        assert!(text.contains("$ACADVER\n1\nAC1015\n"));
        assert!(text.contains("0\nEOF\n"));
    }

    #[test]
    fn missing_owner_writes_zero_and_reports() {
        let mut doc = Document::new(DwgVersion::R2000);
        doc.objects = vec![line_obj(0x20, None, None)];
        let out = write_with_audit(&doc).unwrap();
        let text = String::from_utf8(out.bytes).unwrap();
        assert_eq!(out.missing_owner_handles, vec![0x20]);
        assert!(text.contains("0\nLINE\n5\n20\n330\n0\n100\nAcDbEntity\n8\n0\n62\n7\n"));
    }

    #[test]
    fn acadver_matches_every_version() {
        for v in [
            DwgVersion::R13,
            DwgVersion::R14,
            DwgVersion::R2000,
            DwgVersion::R2004,
            DwgVersion::R2007,
            DwgVersion::R2010,
            DwgVersion::R2013,
            DwgVersion::R2018,
        ] {
            let doc = Document::new(v);
            let out = write(&doc).unwrap();
            let text = String::from_utf8(out).unwrap();
            assert!(text.contains(&format!("$ACADVER\n1\n{}\n", v.acadver())));
        }
    }
}
