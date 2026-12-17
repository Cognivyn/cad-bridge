// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (C) 2026 Cognivyn Infrasys LLP and contributors
//
// Implemented from the ODA Open Design Specification for .dwg files (v5.x)
// and the Autodesk DXF Reference. See docs/provenance.md.

//! Object-stream decoding (stage 2).
//!
//! Implemented from the ODA Open Design Specification for .dwg files:
//! §5.7 (AcDb:Handles), §20.1 (common non-entity object format), §20.2
//! (common entity format), §20.4.1 (Common Entity Data), §20.4.2 (Common
//! Entity Handle Data), and the object prescriptions in §20.4: LINE, CIRCLE,
//! ARC, LWPOLYLINE, POLYLINE_2D, VERTEX_2D, TEXT, MTEXT, INSERT, BLOCK,
//! ENDBLK, SEQEND, POINT, ELLIPSE, SPLINE, LAYER, LTYPE, STYLE, BLOCK_HEADER
//! and DICTIONARY. R2007+ separated streams follow §5.2/§5.9.

use cad_bridge_bits::{BitError, BitReader};
use cad_bridge_core::{
    Arc, Attribute, Block, BlockHeader, Circle, CmColor, Dictionary, Dimension, DimensionKind,
    Document, DwgVersion, Ellipse, EndBlk, Entity, EntityCommon, Face3D, Handle, Hatch, HatchEdge,
    HatchPath, HatchPatternLine, Insert, Layer, Line, Ltype, LtypeDash, LwPolyline, MText, Object,
    ObjectKind, Point, Polyline2D, SeqEnd, Solid, Spline, Style, Text, Vec3, Vertex2D,
};

use crate::container::{Container, ContainerError, SectionId};

/// Errors during DWG decoding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DwgError {
    /// Physical container error.
    Container(ContainerError),
    /// Bitstream codec error.
    Bit(BitError),
    /// Structural error in an object.
    InvalidObject {
        /// Object handle (0 if unknown).
        handle: u64,
        /// What went wrong.
        msg: String,
    },
}

impl std::fmt::Display for DwgError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DwgError::Container(e) => write!(f, "container: {e}"),
            DwgError::Bit(e) => write!(f, "bitstream: {e}"),
            DwgError::InvalidObject { handle, msg } => {
                write!(f, "object {handle:X}: {msg}")
            }
        }
    }
}

impl std::error::Error for DwgError {}

impl From<ContainerError> for DwgError {
    fn from(e: ContainerError) -> Self {
        DwgError::Container(e)
    }
}

impl From<BitError> for DwgError {
    fn from(e: BitError) -> Self {
        DwgError::Bit(e)
    }
}

// ---------------------------------------------------------------------------
// Object type constants (include/dwg.h enum DWG_OBJECT_TYPE)
// ---------------------------------------------------------------------------

const T_TEXT: u16 = 0x01;
const T_ATTRIB: u16 = 0x02;
const T_ATTDEF: u16 = 0x03;
const T_BLOCK: u16 = 0x04;
const T_ENDBLK: u16 = 0x05;
const T_SEQEND: u16 = 0x06;
const T_INSERT: u16 = 0x07;
const T_VERTEX_2D: u16 = 0x0a;
const T_POLYLINE_2D: u16 = 0x0f;
const T_ARC: u16 = 0x11;
const T_CIRCLE: u16 = 0x12;
const T_LINE: u16 = 0x13;
const T_POINT: u16 = 0x1b;
const T_DICTIONARY: u16 = 0x2a;
const T_MTEXT: u16 = 0x2c;
const T_BLOCK_HEADER: u16 = 0x31;
const T_LAYER: u16 = 0x33;
const T_STYLE: u16 = 0x35;
const T_LTYPE: u16 = 0x39;
const T_LWPOLYLINE: u16 = 0x4d;
const T_ELLIPSE: u16 = 0x23;
const T_SPLINE: u16 = 0x24;
const T_SOLID: u16 = 0x1f;
const T_TRACE: u16 = 0x20;
const T_HATCH: u16 = 0x4e;

/// DXF name for a fixed object type.
pub fn type_name(t: u16) -> &'static str {
    match t {
        T_TEXT => "TEXT",
        T_ATTRIB => "ATTRIB",
        T_ATTDEF => "ATTDEF",
        T_BLOCK => "BLOCK",
        T_ENDBLK => "ENDBLK",
        T_SEQEND => "SEQEND",
        T_INSERT => "INSERT",
        0x08 => "MINSERT",
        T_VERTEX_2D => "VERTEX",
        0x0b => "VERTEX_3D",
        T_POLYLINE_2D => "POLYLINE",
        0x10 => "POLYLINE_3D",
        T_ARC => "ARC",
        T_CIRCLE => "CIRCLE",
        T_LINE => "LINE",
        0x14..=0x1a => "DIMENSION",
        T_POINT => "POINT",
        0x1c => "3DFACE",
        0x1f => "SOLID",
        0x20 => "TRACE",
        0x22 => "VIEWPORT",
        T_ELLIPSE => "ELLIPSE",
        T_SPLINE => "SPLINE",
        T_DICTIONARY => "DICTIONARY",
        T_MTEXT => "MTEXT",
        0x30 => "BLOCK_CONTROL",
        T_BLOCK_HEADER => "BLOCK_HEADER",
        0x32 => "LAYER_CONTROL",
        T_LAYER => "LAYER",
        0x34 => "STYLE_CONTROL",
        T_STYLE => "STYLE",
        0x38 => "LTYPE_CONTROL",
        T_LTYPE => "LTYPE",
        0x4d => "LWPOLYLINE",
        0x4e => "HATCH",
        0x52 => "LAYOUT",
        0x1f2 => "PROXY_ENTITY",
        0x1f3 => "PROXY_OBJECT",
        _ => "UNKNOWN",
    }
}

fn is_control_type(t: u16) -> bool {
    matches!(
        t,
        0x30 | 0x32 | 0x34 | 0x38 | 0x3c | 0x3e | 0x40 | 0x42 | 0x44 | 0x46
    )
}

fn is_entity_type(t: u16) -> bool {
    matches!(t,
        0x01..=0x08 | 0x0a..=0x29 | 0x2b..=0x2f | 0x4a | 0x4d | 0x4e | 0x1f2)
}

// ---------------------------------------------------------------------------
// Handle-map parsing (ODA spec §5.7 AcDb:Handles / §3.2.6)
// ---------------------------------------------------------------------------

/// One object-map entry: handle and byte offset in the objects stream.
#[derive(Debug, Clone, Copy)]
pub struct HandleEntry {
    /// Object handle.
    pub handle: u64,
    /// Byte offset of the object in the objects stream.
    pub offset: usize,
}

/// Parse the `AcDb:Handles` section into `(handle, offset)` pairs.
pub fn read_handle_map(data: &[u8]) -> Result<Vec<HandleEntry>, DwgError> {
    let mut entries = Vec::new();
    let mut pos = 0usize;
    while pos + 2 <= data.len() {
        // ODA spec §5.7: the page size field includes its own 2-byte header
        // (the page length is measured from the start of the size field).
        let secpos = pos;
        let section_size = u16::from_be_bytes([data[pos], data[pos + 1]]) as usize;
        pos += 2;
        if section_size > 2040 {
            return Err(DwgError::InvalidObject {
                handle: 0,
                msg: "handles page size greater than 2040".to_string(),
            });
        }
        let mut last_offset: i64 = 0;
        let mut pre_handle: u64 = 0;
        while pos - secpos < section_size && pos < data.len() {
            let oldpos = pos;
            let mut br = BitReader::new(&data[pos..], DwgVersion::R2000, 4);
            let handleoff = br.read_umc()?;
            let offset = br.read_mc()?;
            let consumed = br.byte_pos();
            if consumed == 0 {
                break;
            }
            pos += consumed;
            last_offset += offset;
            pre_handle = pre_handle.wrapping_add(handleoff);
            if last_offset < 0 {
                return Err(DwgError::InvalidObject {
                    handle: pre_handle,
                    msg: "negative object offset".to_string(),
                });
            }
            entries.push(HandleEntry {
                handle: pre_handle,
                offset: last_offset as usize,
            });
            if pos == oldpos {
                break;
            }
        }
        if pos == secpos {
            break;
        }
        // CRC RS_BE follows the page
        if pos + 2 <= data.len() {
            pos += 2;
        }
        if section_size <= 2 {
            break;
        }
    }
    Ok(entries)
}

// ---------------------------------------------------------------------------
// Bitstream helpers for object decoding
// ---------------------------------------------------------------------------

/// Resolve a handle reference code to an absolute handle
/// (ODA spec §2.13 HANDLE REFERENCES).
fn resolve_handle(h: &Handle, obj_handle: u64) -> Option<u64> {
    let v = match h.code {
        0x06 => obj_handle.wrapping_add(1),
        0x08 => obj_handle.wrapping_sub(1),
        0x0a => obj_handle.wrapping_add(h.value),
        0x0c => obj_handle.wrapping_sub(h.value),
        0x0e => obj_handle,
        _ => h.value,
    };
    if v == 0 {
        None
    } else {
        Some(v)
    }
}

struct ObjReader<'a> {
    version: DwgVersion,
    data: BitReader<'a>,
    hdl: BitReader<'a>,
    strm: BitReader<'a>,
    has_strings: bool,
    obj_handle: u64,
    bitsize: u32,
    size: usize,
}

impl<'a> ObjReader<'a> {
    fn read_b(&mut self) -> Result<bool, DwgError> {
        Ok(self.data.read_b()?)
    }
    fn read_bb(&mut self) -> Result<u8, DwgError> {
        Ok(self.data.read_bb()?)
    }
    fn read_rc(&mut self) -> Result<u8, DwgError> {
        Ok(self.data.read_rc()?)
    }
    fn read_rl(&mut self) -> Result<u32, DwgError> {
        Ok(self.data.read_rl()?)
    }
    fn read_rd(&mut self) -> Result<f64, DwgError> {
        Ok(self.data.read_rd()?)
    }
    fn read_bs(&mut self) -> Result<i16, DwgError> {
        Ok(self.data.read_bs()?)
    }
    fn read_bl(&mut self) -> Result<i32, DwgError> {
        Ok(self.data.read_bl()?)
    }
    fn read_bd(&mut self) -> Result<f64, DwgError> {
        Ok(self.data.read_bd()?)
    }
    fn read_dd(&mut self, default: f64) -> Result<f64, DwgError> {
        Ok(self.data.read_dd(default)?)
    }
    fn read_bt(&mut self) -> Result<f64, DwgError> {
        Ok(self.data.read_bt()?)
    }
    fn read_be(&mut self) -> Result<Vec3, DwgError> {
        let (x, y, z) = self.data.read_be()?;
        Ok(Vec3::new(x, y, z))
    }
    fn read_3bd(&mut self) -> Result<Vec3, DwgError> {
        let x = self.read_bd()?;
        let y = self.read_bd()?;
        let z = self.read_bd()?;
        Ok(Vec3::new(x, y, z))
    }
    fn read_3dd(&mut self, default: Vec3) -> Result<Vec3, DwgError> {
        let x = self.read_dd(default.x)?;
        let y = self.read_dd(default.y)?;
        let z = self.read_dd(default.z)?;
        Ok(Vec3::new(x, y, z))
    }
    fn read_2rd(&mut self) -> Result<(f64, f64), DwgError> {
        let x = self.read_rd()?;
        let y = self.read_rd()?;
        Ok((x, y))
    }
    fn read_2dd(&mut self, def: (f64, f64)) -> Result<(f64, f64), DwgError> {
        let x = self.read_dd(def.0)?;
        let y = self.read_dd(def.1)?;
        Ok((x, y))
    }
    /// `FIELD_TV` — always from the data stream.
    fn read_tv(&mut self) -> Result<String, DwgError> {
        Ok(self.data.read_tv()?)
    }
    /// `FIELD_T` — TU from the string stream on R2007+, TV from data before.
    fn read_t(&mut self) -> Result<String, DwgError> {
        if self.version >= DwgVersion::R2007 {
            if self.has_strings {
                Ok(self.strm.read_tu()?)
            } else {
                Ok(String::new())
            }
        } else {
            Ok(self.data.read_tv()?)
        }
    }
    fn read_href_from(r: &mut BitReader<'_>, obj_handle: u64) -> Result<Option<u64>, DwgError> {
        let h = r.read_h(0)?;
        Ok(resolve_handle(&h, obj_handle))
    }
    /// Handle from the handle stream.
    fn read_hdl(&mut self) -> Result<Option<u64>, DwgError> {
        Self::read_href_from(&mut self.hdl, self.obj_handle)
    }
    fn read_hdl_vec(&mut self, n: usize) -> Result<Vec<u64>, DwgError> {
        let mut v = Vec::with_capacity(n.min(65536));
        for _ in 0..n {
            // Keep null handles as 0 so vector positions stay aligned with
            // the owning list (e.g. DICTIONARY texts vs itemhandles).
            v.push(self.read_hdl()?.unwrap_or(0));
        }
        Ok(v)
    }
    fn read_cmc(&mut self) -> Result<CmColor, DwgError> {
        let c = if self.version >= DwgVersion::R2007 {
            self.data.read_cmc_with_strings(&mut self.strm)?
        } else {
            self.data.read_cmc()?
        };
        Ok(c)
    }
}

/// Locate the R2007+ string stream (ODA spec §5.9/§20.2).
/// Returns `(start_bit, has_strings)`.
fn find_string_stream(
    buf: &[u8],
    version: DwgVersion,
    bitsize: u32,
) -> Result<(usize, bool), DwgError> {
    if bitsize == 0 || bitsize as usize > buf.len() * 8 {
        return Ok((0, false));
    }
    let mut r = BitReader::new(buf, version, 4);
    r.set_pos(bitsize as usize - 1)?;
    let has = r.read_b()?;
    if !has {
        return Ok((0, false));
    }
    if bitsize < 18 {
        return Ok((0, false));
    }
    // bit_advance(-1), byte -= 2, read RS, byte -= 2
    r.set_pos(bitsize as usize - 17)?;
    let data_size = r.read_rs()? as u32;
    let start = if data_size < bitsize {
        bitsize as usize - 17 - data_size as usize
    } else {
        0
    };
    Ok((start, true))
}

/// Build the three streams for an object buffer.
fn new_reader<'a>(
    buf: &'a [u8],
    version: DwgVersion,
    bit_offset: usize,
    obj_handle: u64,
    size: usize,
    _handle_size: u8,
    header_bitsize: Option<u32>,
) -> Result<ObjReader<'a>, DwgError> {
    let mut data = BitReader::new(buf, version, _handle_size);
    data.set_pos(bit_offset)?;
    let mut bitsize: u32;
    let mut hdl;
    let mut strm;
    let mut has_strings = false;

    if version >= DwgVersion::R2010 {
        bitsize = header_bitsize.unwrap_or((size * 8) as u32);
        if bitsize as usize > buf.len() * 8 {
            bitsize = (buf.len() * 8) as u32;
        }
        hdl = data.clone();
        hdl.set_pos(bitsize as usize)?;
        let (start, has) = find_string_stream(buf, version, bitsize)?;
        has_strings = has;
        strm = data.clone();
        strm.set_pos(start)?;
    } else if version >= DwgVersion::R2007 {
        bitsize = data.read_rl()?;
        if bitsize as usize > buf.len() * 8 {
            return Err(DwgError::InvalidObject {
                handle: obj_handle,
                msg: "bitsize larger than object".to_string(),
            });
        }
        hdl = data.clone();
        hdl.set_pos(bitsize as usize)?;
        let (start, has) = find_string_stream(buf, version, bitsize)?;
        has_strings = has;
        strm = data.clone();
        strm.set_pos(start)?;
    } else if version >= DwgVersion::R2000 {
        bitsize = data.read_rl()?;
        if bitsize as usize > buf.len() * 8 {
            return Err(DwgError::InvalidObject {
                handle: obj_handle,
                msg: "bitsize larger than object".to_string(),
            });
        }
        hdl = data.clone();
        hdl.set_pos(bitsize as usize)?;
        strm = data.clone();
    } else {
        // R13/R14: bitsize is read later (in common entity/object data)
        bitsize = 0;
        hdl = data.clone();
        strm = data.clone();
    }
    let _ = &mut hdl;
    let _ = &mut strm;
    Ok(ObjReader {
        version,
        data,
        hdl,
        strm,
        has_strings,
        obj_handle,
        bitsize,
        size,
    })
}

// ---------------------------------------------------------------------------
// Extended Entity Data (EED) skip (ODA spec §20.4)
// ---------------------------------------------------------------------------

fn skip_extended_data(ctx: &mut ObjReader) -> Result<(), DwgError> {
    loop {
        let size = ctx.read_bs()?;
        if size == 0 {
            break;
        }
        if size < 0 || size as usize > ctx.size {
            return Err(DwgError::InvalidObject {
                handle: ctx.obj_handle,
                msg: "invalid EED size".to_string(),
            });
        }
        let _h = ctx.data.read_h(0)?;
        for _ in 0..size {
            let _ = ctx.read_rc()?;
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Common entity data / handles
// ---------------------------------------------------------------------------

struct EntityHeaderState {
    common: EntityCommon,
    num_reactors: i32,
    isbylayerlt: bool,
    nolinks: bool,
    is_xdic_missing: bool,
}

/// Common Entity Data (ODA spec §20.4.1, R13+).
fn read_entity_data(ctx: &mut ObjReader) -> Result<EntityHeaderState, DwgError> {
    let mut st = EntityHeaderState {
        common: EntityCommon::default(),
        num_reactors: 0,
        isbylayerlt: false,
        nolinks: false,
        is_xdic_missing: false,
    };

    // preview_exists + preview data
    let preview_exists = ctx.read_b()?;
    if preview_exists {
        let preview_size: u64 = if ctx.version >= DwgVersion::R2010 {
            ctx.data.read_bll()?
        } else {
            ctx.read_rl()? as u64
        };
        if preview_size > ctx.size as u64 {
            return Err(DwgError::InvalidObject {
                handle: ctx.obj_handle,
                msg: "invalid preview size".to_string(),
            });
        }
        for _ in 0..preview_size {
            let _ = ctx.read_rc()?;
        }
    }

    // R13/R14 read bitsize here and start the handle stream
    if ctx.version < DwgVersion::R2000 {
        let bitsize = ctx.read_rl()?;
        let max_bits = (ctx.size * 8) as u32;
        ctx.bitsize = if bitsize > max_bits {
            max_bits
        } else {
            bitsize
        };
        ctx.hdl = ctx.data.clone();
        ctx.hdl.set_pos(ctx.bitsize as usize)?;
        ctx.strm = ctx.data.clone();
    }

    // entmode BB, num_reactors BL
    st.common.entmode = ctx.read_bb()?;
    st.num_reactors = ctx.read_bl()?;
    if st.num_reactors < 0 || st.num_reactors > 100000 {
        return Err(DwgError::InvalidObject {
            handle: ctx.obj_handle,
            msg: "invalid num_reactors".to_string(),
        });
    }
    if ctx.version < DwgVersion::R2000 {
        st.isbylayerlt = ctx.read_b()?;
        st.common.ltype_flags = if st.isbylayerlt { 0 } else { 3 };
    }
    if ctx.version >= DwgVersion::R2004 {
        st.is_xdic_missing = ctx.read_b()?;
    }
    if ctx.version <= DwgVersion::R2000 {
        st.nolinks = ctx.read_b()?;
    }
    if ctx.version >= DwgVersion::R2013 {
        let _has_ds_data = ctx.read_b()?;
    }

    // colour
    if ctx.version >= DwgVersion::R2004 {
        let raw = ctx.read_bs()? as u32;
        let mut color = CmColor {
            flag: (raw >> 8) as u8,
            index: (raw & 0x1ff) as i16,
            ..CmColor::default()
        };
        if color.flag & 0x40 != 0 {
            // colour book handle read later from the handle stream
        } else if color.flag & 0x80 != 0 {
            color.rgb = ctx.read_bl()? as u32;
        }
        if color.flag & 0x20 != 0 {
            let _alpha_raw = ctx.read_bl()?;
        }
        if (color.flag & 0x41) == 0x41 {
            color.name = Some(ctx.read_tv()?);
        }
        if (color.flag & 0x42) == 0x42 {
            color.book_name = Some(ctx.read_tv()?);
        }
        st.common.color = color;
    } else {
        st.common.color = ctx.read_cmc()?;
    }

    st.common.ltype_scale = ctx.read_bd()?;

    if ctx.version >= DwgVersion::R2000 {
        st.common.ltype_flags = ctx.read_bb()?;
        // ODA spec §20.4.1: plotstyle_flags in the R2000 block is pre-R2007;
        // R2007+ carries it in its own block below.
        if ctx.version < DwgVersion::R2007 {
            st.common.plotstyle_flags = ctx.read_bb()?;
        }
    }
    if ctx.version >= DwgVersion::R2007 {
        st.common.material_flags = ctx.read_bb()?;
        st.common.plotstyle_flags = ctx.read_bb()?;
        st.common.shadow_flags = ctx.read_rc()?;
    }
    if ctx.version >= DwgVersion::R2010 {
        let _full = ctx.read_b()?;
        let _face = ctx.read_b()?;
        let _edge = ctx.read_b()?;
    }
    st.common.invisible = ctx.read_bs()?;
    if ctx.version >= DwgVersion::R2000 {
        st.common.lineweight = ctx.read_rc()?;
    } else {
        st.common.lineweight = 29; // ByLayer
    }
    Ok(st)
}

/// Common Entity Handle Data (ODA spec §20.4.2) — returns the owner handle.
fn read_entity_handles(
    ctx: &mut ObjReader,
    st: &mut EntityHeaderState,
) -> Result<Option<u64>, DwgError> {
    let mut owner = None;
    if st.common.entmode == 0 {
        owner = ctx.read_hdl()?;
        st.common.has_owner_handle = true;
    }
    // reactors
    for _ in 0..st.num_reactors {
        let _ = ctx.read_hdl()?;
    }
    // xdic (ENT_XDICOBJHANDLE: omitted on R2004+ when is_xdic_missing)
    if !(ctx.version >= DwgVersion::R2004 && st.is_xdic_missing) {
        let _xdic = ctx.read_hdl()?;
    }
    if ctx.version >= DwgVersion::R2004 && st.common.color.flag & 0x40 != 0 {
        let _color_handle = ctx.read_hdl()?;
    }
    // ODA spec §20.4.2 handle order:
    //   R13/R14: layer, ltype?, prev, next
    //   R2000:   prev, next, layer, ltype?, plotstyle?
    //   R2004+:  color book handle?, layer, ltype?, ...
    //   R2007+:  ..., material?, shadow?, plotstyle?
    if ctx.version < DwgVersion::R2000 {
        st.common.layer = ctx.read_hdl()?;
        if !st.isbylayerlt {
            st.common.ltype = ctx.read_hdl()?;
        }
    }
    if ctx.version <= DwgVersion::R2000 && !st.nolinks {
        let _prev = ctx.read_hdl()?;
        let _next = ctx.read_hdl()?;
    }
    if ctx.version >= DwgVersion::R2000 {
        st.common.layer = ctx.read_hdl()?;
        if st.common.ltype_flags == 3 {
            st.common.ltype = ctx.read_hdl()?;
        }
        if ctx.version >= DwgVersion::R2007 {
            if st.common.material_flags == 3 {
                let _material = ctx.read_hdl()?;
            }
            if st.common.shadow_flags == 3 {
                let _shadow = ctx.read_hdl()?;
            }
        }
        if st.common.plotstyle_flags == 3 {
            let _plotstyle = ctx.read_hdl()?;
        }
    }
    Ok(owner)
}

// ---------------------------------------------------------------------------
// Entity-specific decoders (data fields + specific handles)
// ---------------------------------------------------------------------------

fn decode_line(ctx: &mut ObjReader, common: EntityCommon) -> Result<Entity, DwgError> {
    let (start, end) = if ctx.version < DwgVersion::R2000 {
        let s = ctx.read_3bd()?;
        let e = ctx.read_3bd()?;
        (s, e)
    } else {
        let z_is_zero = ctx.read_b()?;
        let sx = ctx.read_rd()?;
        let ex = ctx.read_dd(sx)?;
        let sy = ctx.read_rd()?;
        let ey = ctx.read_dd(sy)?;
        let (sz, ez) = if z_is_zero {
            (0.0, 0.0)
        } else {
            let sz = ctx.read_rd()?;
            let ez = ctx.read_dd(sz)?;
            (sz, ez)
        };
        (Vec3::new(sx, sy, sz), Vec3::new(ex, ey, ez))
    };
    let thickness = ctx.read_bt()?;
    let extrusion = ctx.read_be()?;
    Ok(Entity::Line(Line {
        common,
        start,
        end,
        thickness,
        extrusion,
    }))
}

fn decode_circle(ctx: &mut ObjReader, common: EntityCommon) -> Result<Entity, DwgError> {
    let center = ctx.read_3bd()?;
    let radius = ctx.read_bd()?;
    let thickness = ctx.read_bt()?;
    let extrusion = ctx.read_be()?;
    Ok(Entity::Circle(Circle {
        common,
        center,
        radius,
        thickness,
        extrusion,
    }))
}

fn decode_arc(ctx: &mut ObjReader, common: EntityCommon) -> Result<Entity, DwgError> {
    let center = ctx.read_3bd()?;
    let radius = ctx.read_bd()?;
    let thickness = ctx.read_bt()?;
    let extrusion = ctx.read_be()?;
    let start_angle = ctx.read_bd()?;
    let end_angle = ctx.read_bd()?;
    Ok(Entity::Arc(Arc {
        common,
        center,
        radius,
        thickness,
        extrusion,
        start_angle,
        end_angle,
    }))
}

fn decode_point(ctx: &mut ObjReader, common: EntityCommon) -> Result<Entity, DwgError> {
    let x = ctx.read_bd()?;
    let y = ctx.read_bd()?;
    let z = ctx.read_bd()?;
    let thickness = ctx.read_bt()?;
    let extrusion = ctx.read_be()?;
    let x_ang = ctx.read_bd()?;
    Ok(Entity::Point(Point {
        common,
        x,
        y,
        z,
        thickness,
        extrusion,
        x_ang,
    }))
}

fn decode_ellipse(ctx: &mut ObjReader, common: EntityCommon) -> Result<Entity, DwgError> {
    let center = ctx.read_3bd()?;
    let sm_axis = ctx.read_3bd()?;
    let extrusion = ctx.read_3bd()?;
    let axis_ratio = ctx.read_bd()?;
    let start_angle = ctx.read_bd()?;
    let end_angle = ctx.read_bd()?;
    Ok(Entity::Ellipse(Ellipse {
        common,
        center,
        sm_axis,
        extrusion,
        axis_ratio,
        start_angle,
        end_angle,
    }))
}

fn decode_lwpolyline(ctx: &mut ObjReader, common: EntityCommon) -> Result<Entity, DwgError> {
    let flag = ctx.read_bs()?;
    let mut const_width = 0.0;
    let mut elevation = 0.0;
    let mut thickness = 0.0;
    let mut extrusion = Vec3::new(0.0, 0.0, 1.0);
    if flag & 4 != 0 {
        const_width = ctx.read_bd()?;
    }
    if flag & 8 != 0 {
        elevation = ctx.read_bd()?;
    }
    if flag & 2 != 0 {
        thickness = ctx.read_bd()?;
    }
    if flag & 1 != 0 {
        extrusion = ctx.read_3bd()?;
    }
    let num_points = ctx.read_bl()?;
    if !(0..=20000).contains(&num_points) {
        return Err(DwgError::InvalidObject {
            handle: ctx.obj_handle,
            msg: "invalid LWPOLYLINE.num_points".to_string(),
        });
    }
    let num_points = num_points as usize;
    let mut num_bulges = 0usize;
    let mut num_vertexids = 0usize;
    let mut num_widths = 0usize;
    if flag & 16 != 0 {
        num_bulges = ctx.read_bl()?.max(0) as usize;
    }
    if ctx.version >= DwgVersion::R2010 && flag & 1024 != 0 {
        num_vertexids = ctx.read_bl()?.max(0) as usize;
    }
    if flag & 32 != 0 {
        num_widths = ctx.read_bl()?.max(0) as usize;
    }
    let mut points = Vec::with_capacity(num_points);
    if ctx.version < DwgVersion::R2000 {
        for _ in 0..num_points {
            let (x, y) = ctx.read_2rd()?;
            points.push([x, y]);
        }
    } else if num_points > 0 {
        let (x, y) = ctx.read_2rd()?;
        points.push([x, y]);
        let mut prev = [x, y];
        for _ in 1..num_points {
            let nx = ctx.read_dd(prev[0])?;
            let ny = ctx.read_dd(prev[1])?;
            prev = [nx, ny];
            points.push(prev);
        }
    }
    let mut bulges = Vec::with_capacity(num_bulges.min(num_points));
    for _ in 0..num_bulges {
        bulges.push(ctx.read_bd()?);
    }
    let mut vertexids = Vec::with_capacity(num_vertexids.min(num_points));
    for _ in 0..num_vertexids {
        vertexids.push(ctx.read_bl()?);
    }
    let mut widths = Vec::with_capacity(num_widths.min(100_000));
    for _ in 0..num_widths {
        let start = ctx.read_bd()?;
        let end = ctx.read_bd()?;
        widths.push([start, end]);
    }
    Ok(Entity::LwPolyline(LwPolyline {
        common,
        flag,
        const_width,
        elevation,
        thickness,
        extrusion,
        points,
        bulges,
        widths,
        vertexids,
    }))
}

fn decode_vertex2d(ctx: &mut ObjReader, common: EntityCommon) -> Result<Entity, DwgError> {
    let flag = ctx.read_rc()?;
    let point = ctx.read_3bd()?;
    let mut start_width = ctx.read_bd()?;
    let end_width = if start_width < 0.0 {
        start_width = -start_width;
        start_width
    } else {
        ctx.read_bd()?
    };
    let bulge = ctx.read_bd()?;
    let id = if ctx.version >= DwgVersion::R2010 {
        ctx.read_bl()?
    } else {
        0
    };
    let tangent_dir = ctx.read_bd()?;
    Ok(Entity::Vertex2D(Vertex2D {
        common,
        flag,
        point,
        start_width,
        end_width,
        bulge,
        tangent_dir,
        id,
    }))
}

fn decode_text(ctx: &mut ObjReader, common: EntityCommon) -> Result<Entity, DwgError> {
    let (
        elevation,
        ins_pt,
        alignment_pt,
        extrusion,
        thickness,
        oblique_angle,
        rotation,
        height,
        width_factor,
        text_value,
        generation,
        horiz_alignment,
        vert_alignment,
    ) = if ctx.version < DwgVersion::R2000 {
        let elevation = ctx.read_bd()?;
        let (ix, iy) = ctx.read_2rd()?;
        let ins_pt = Vec3::new(ix, iy, 0.0);
        let (ax, ay) = ctx.read_2rd()?;
        let alignment_pt = Vec3::new(ax, ay, 0.0);
        let extrusion = ctx.read_3bd()?;
        let thickness = ctx.read_bd()?;
        let oblique_angle = ctx.read_bd()?;
        let rotation = ctx.read_bd()?;
        let height = ctx.read_bd()?;
        let width_factor = ctx.read_bd()?;
        let text_value = ctx.read_tv()?;
        let generation = ctx.read_bs()?;
        let horiz_alignment = ctx.read_bs()?;
        let vert_alignment = ctx.read_bs()?;
        (
            elevation,
            ins_pt,
            alignment_pt,
            extrusion,
            thickness,
            oblique_angle,
            rotation,
            height,
            width_factor,
            text_value,
            generation,
            horiz_alignment,
            vert_alignment,
        )
    } else {
        let dataflags = ctx.read_rc()?;
        let elevation = if dataflags & 0x01 == 0 {
            ctx.read_rd()?
        } else {
            0.0
        };
        let (ix, iy) = ctx.read_2rd()?;
        let ins_pt = Vec3::new(ix, iy, 0.0);
        let alignment_pt = if dataflags & 0x02 == 0 {
            let (ax, ay) = ctx.read_2dd((ix, iy))?;
            Vec3::new(ax, ay, 0.0)
        } else {
            ins_pt
        };
        let extrusion = ctx.read_be()?;
        let thickness = ctx.read_bt()?;
        let oblique_angle = if dataflags & 0x04 == 0 {
            ctx.read_rd()?
        } else {
            0.0
        };
        let rotation = if dataflags & 0x08 == 0 {
            ctx.read_rd()?
        } else {
            0.0
        };
        let height = ctx.read_rd()?;
        let width_factor = if dataflags & 0x10 == 0 {
            ctx.read_rd()?
        } else {
            1.0
        };
        let text_value = ctx.read_t()?;
        let generation = if dataflags & 0x20 == 0 {
            ctx.read_bs()?
        } else {
            0
        };
        let horiz_alignment = if dataflags & 0x40 == 0 {
            ctx.read_bs()?
        } else {
            0
        };
        let vert_alignment = if dataflags & 0x80 == 0 {
            ctx.read_bs()?
        } else {
            0
        };
        (
            elevation,
            ins_pt,
            alignment_pt,
            extrusion,
            thickness,
            oblique_angle,
            rotation,
            height,
            width_factor,
            text_value,
            generation,
            horiz_alignment,
            vert_alignment,
        )
    };
    let style = ctx.read_hdl()?;
    Ok(Entity::Text(Text {
        common,
        elevation,
        ins_pt,
        alignment_pt,
        extrusion,
        thickness,
        oblique_angle,
        rotation,
        height,
        width_factor,
        text_value,
        generation,
        horiz_alignment,
        vert_alignment,
        style,
    }))
}

fn decode_mtext(ctx: &mut ObjReader, common: EntityCommon) -> Result<Entity, DwgError> {
    let ins_pt = ctx.read_3bd()?;
    let extrusion = ctx.read_3bd()?;
    let x_axis_dir = ctx.read_3bd()?;
    let rect_width = ctx.read_bd()?;
    let rect_height = if ctx.version >= DwgVersion::R2007 {
        ctx.read_bd()?
    } else {
        0.0
    };
    let text_height = ctx.read_bd()?;
    let attachment = ctx.read_bs()?;
    let flow_dir = ctx.read_bs()?;
    let extents_height = ctx.read_bd()?;
    let extents_width = ctx.read_bd()?;
    let text = ctx.read_t()?;
    let mut linespace_style = 0;
    let mut linespace_factor = 1.0;
    if ctx.version >= DwgVersion::R2000 {
        linespace_style = ctx.read_bs()?;
        linespace_factor = ctx.read_bd()?;
        let _unknown_b0 = ctx.read_b()?;
    }
    let mut bg_fill_flag = 0;
    let mut bg_fill_scale = 1.5;
    let mut bg_fill_color = CmColor::default();
    let mut bg_fill_trans = 0;
    if ctx.version >= DwgVersion::R2004 {
        bg_fill_flag = ctx.read_bl()?;
        let mask = if ctx.version >= DwgVersion::R2018 {
            17
        } else {
            1
        };
        if bg_fill_flag & mask != 0 {
            bg_fill_scale = ctx.read_bd()?;
            bg_fill_color = ctx.read_cmc()?;
            bg_fill_trans = ctx.read_bl()?;
        }
    }
    if ctx.version >= DwgVersion::R2018 {
        let is_not_annotative = ctx.read_b()?;
        if is_not_annotative {
            // AnnotScaleObjectEmbedded: class_version, default_flag, appid
            // handle (handle stream), ignore_attachment, redundant fields,
            // column fields. We consume the fields we need for DXF and skip
            // the optional column block.
            let _class_version = ctx.read_bs()?;
            let _default_flag = ctx.read_b()?;
            let _appid = ctx.read_hdl()?;
            let _ignore_attachment = ctx.read_bl()?;
            let _x_axis = ctx.read_3bd()?;
            let _ins = ctx.read_3bd()?;
            let _rw = ctx.read_bd()?;
            let _rh = ctx.read_bd()?;
            let _ew = ctx.read_bd()?;
            let _eh = ctx.read_bd()?;
            let column_type = ctx.read_bs()?;
            if column_type > 0 && column_type <= 2 {
                let _num = ctx.read_bl()?;
                let _column_width = ctx.read_bd()?;
                let _gutter = ctx.read_bd()?;
                let _auto_height = ctx.read_b()?;
                let _flow_reversed = ctx.read_b()?;
            }
        }
    }
    // style handle (read from the handle stream; common handles were already
    // consumed by the caller)
    let style = ctx.read_hdl()?;
    Ok(Entity::MText(MText {
        common,
        ins_pt,
        extrusion,
        x_axis_dir,
        rect_width,
        rect_height,
        text_height,
        attachment,
        flow_dir,
        extents_height,
        extents_width,
        text,
        style,
        linespace_style,
        linespace_factor,
        bg_fill_flag,
        bg_fill_scale,
        bg_fill_color,
        bg_fill_trans,
    }))
}

fn decode_insert(ctx: &mut ObjReader, common: EntityCommon) -> Result<Entity, DwgError> {
    let ins_pt = ctx.read_3bd()?;
    let mut scale = Vec3::new(1.0, 1.0, 1.0);
    if ctx.version < DwgVersion::R2000 {
        let x = ctx.read_bd()?;
        let y = ctx.read_bd()?;
        let z = ctx.read_bd()?;
        scale = Vec3::new(x, y, z);
    } else {
        let scale_flag = ctx.read_bb()?;
        match scale_flag {
            3 => {}
            1 => {
                let y = ctx.read_dd(1.0)?;
                let z = ctx.read_dd(1.0)?;
                scale = Vec3::new(1.0, y, z);
            }
            2 => {
                let x = ctx.read_rd()?;
                scale = Vec3::new(x, x, x);
            }
            _ => {
                let x = ctx.read_rd()?;
                let y = ctx.read_dd(x)?;
                let z = ctx.read_dd(x)?;
                scale = Vec3::new(x, y, z);
            }
        }
    }
    let rotation = ctx.read_bd()?;
    let extrusion = ctx.read_3bd()?;
    let has_attribs = ctx.read_b()?;
    let mut num_owned = 0;
    if ctx.version >= DwgVersion::R2004 && has_attribs {
        num_owned = ctx.read_bl()?;
    }
    // entity-specific handles
    let block_header = ctx.read_hdl()?;
    let mut first_attrib = None;
    let mut last_attrib = None;
    let mut attribs = Vec::new();
    let mut seqend = None;
    if has_attribs {
        if ctx.version < DwgVersion::R2004 {
            first_attrib = ctx.read_hdl()?;
            last_attrib = ctx.read_hdl()?;
        } else if (0..0xf00000).contains(&num_owned) {
            attribs = ctx.read_hdl_vec(num_owned as usize)?;
        }
        seqend = ctx.read_hdl()?;
    }
    Ok(Entity::Insert(Insert {
        common,
        ins_pt,
        scale,
        rotation,
        extrusion,
        has_attribs,
        num_owned,
        block_header,
        attribs,
        first_attrib,
        last_attrib,
        seqend,
    }))
}

fn decode_block(ctx: &mut ObjReader, common: EntityCommon) -> Result<Entity, DwgError> {
    let name = ctx.read_t()?;
    Ok(Entity::Block(Block { common, name }))
}

fn decode_spline(ctx: &mut ObjReader, common: EntityCommon) -> Result<Entity, DwgError> {
    let scenario_raw = ctx.read_bl()?;
    let mut splineflags = 0i32;
    let mut knotparam = 0i32;
    if ctx.version >= DwgVersion::R2013 {
        splineflags = ctx.read_bl()?;
        knotparam = ctx.read_bl()?;
    }
    // ODA spec §20.4.40: the scenario becomes 1 if the knot parameter is
    // Custom (15) or the spline has no fit data, otherwise 2. Pre-R2013 files
    // use the stored scenario (odd values are control-point splines).
    let scenario = if ctx.version >= DwgVersion::R2013 {
        if knotparam == 15 || (splineflags & 1) == 0 {
            1
        } else {
            2
        }
    } else {
        scenario_raw
    };
    let control_points = scenario & 1 != 0;
    let mut rational = false;
    let mut closed = false;
    let mut periodic = false;
    let mut weighted = false;
    let mut knot_tol = 0.0000001;
    let mut ctrl_tol = 0.0000001;
    let mut fit_tol = 0.0000001;
    let mut knots = Vec::new();
    let mut ctrl_pts = Vec::new();
    let mut fit_pts = Vec::new();
    let mut beg_tan_vec = Vec3::default();
    let mut end_tan_vec = Vec3::default();

    let degree = ctx.read_bl()?;
    let mut num_fit_pts: i32 = 0;
    if !control_points {
        fit_tol = ctx.read_bd()?;
        beg_tan_vec = ctx.read_3bd()?;
        end_tan_vec = ctx.read_3bd()?;
        num_fit_pts = ctx.read_bl()?;
        if !(0..=100_000).contains(&num_fit_pts) {
            return Err(DwgError::InvalidObject {
                handle: ctx.obj_handle,
                msg: "invalid SPLINE.num_fit_pts".to_string(),
            });
        }
    }
    if control_points {
        rational = ctx.read_b()?;
        closed = ctx.read_b()?;
        periodic = ctx.read_b()?;
        knot_tol = ctx.read_bd()?;
        ctrl_tol = ctx.read_bd()?;
        let num_knots = ctx.read_bl()?;
        let num_ctrl_pts = ctx.read_bl()?;
        if !(0..=10000).contains(&num_knots) {
            return Err(DwgError::InvalidObject {
                handle: ctx.obj_handle,
                msg: "invalid SPLINE.num_knots".to_string(),
            });
        }
        weighted = ctx.read_b()?;
        if !(0..=100_000).contains(&num_ctrl_pts) {
            return Err(DwgError::InvalidObject {
                handle: ctx.obj_handle,
                msg: "invalid SPLINE.num_ctrl_pts".to_string(),
            });
        }
        for _ in 0..num_knots {
            knots.push(ctx.read_bd()?);
        }
        for _ in 0..num_ctrl_pts {
            let p = ctx.read_3bd()?;
            let w = if weighted { ctx.read_bd()? } else { 0.0 };
            ctrl_pts.push([p.x, p.y, p.z, w]);
        }
    } else {
        for _ in 0..num_fit_pts {
            fit_pts.push(ctx.read_3bd()?);
        }
    }
    Ok(Entity::Spline(Spline {
        common,
        scenario,
        degree,
        rational,
        closed,
        periodic,
        weighted,
        knot_tol,
        ctrl_tol,
        fit_tol,
        knots,
        ctrl_pts,
        fit_pts,
        beg_tan_vec,
        end_tan_vec,
    }))
}

// ---------------------------------------------------------------------------
// Object decoders (tables, dictionary)
// ---------------------------------------------------------------------------

struct ObjectHeaderState {
    owner: Option<u64>,
}

/// Common object header + Common Object Handle Data (ODA spec §20.1, R13+).
fn read_object_data(ctx: &mut ObjReader, is_control: bool) -> Result<ObjectHeaderState, DwgError> {
    // handle H from data stream
    let h = ctx.data.read_h(0)?;
    if h.value == 0 || h.size == 0 {
        return Err(DwgError::InvalidObject {
            handle: ctx.obj_handle,
            msg: "invalid object handle".to_string(),
        });
    }
    ctx.obj_handle = h.value;
    skip_extended_data(ctx)?;
    if ctx.version < DwgVersion::R2000 {
        let bitsize = ctx.read_rl()?;
        let max_bits = (ctx.size * 8) as u32;
        ctx.bitsize = if bitsize > max_bits {
            max_bits
        } else {
            bitsize
        };
        ctx.hdl = ctx.data.clone();
        ctx.hdl.set_pos(ctx.bitsize as usize)?;
        ctx.strm = ctx.data.clone();
    }
    let num_reactors = ctx.read_bl()?;
    if !(0..=100000).contains(&num_reactors) {
        return Err(DwgError::InvalidObject {
            handle: ctx.obj_handle,
            msg: "invalid num_reactors".to_string(),
        });
    }
    let mut is_xdic_missing = false;
    if ctx.version >= DwgVersion::R2004 {
        is_xdic_missing = ctx.read_b()?;
    }
    if ctx.version >= DwgVersion::R2013 {
        let _has_ds_data = ctx.read_b()?;
    }
    let mut owner = None;
    if !is_control {
        owner = ctx.read_hdl()?;
        for _ in 0..num_reactors {
            let _ = ctx.read_hdl()?;
        }
        // XDICOBJHANDLE: omitted on R2004+ when is_xdic_missing
        if !(ctx.version >= DwgVersion::R2004 && is_xdic_missing) {
            let _xdic = ctx.read_hdl()?;
        }
    }
    Ok(ObjectHeaderState { owner })
}

fn decode_layer(ctx: &mut ObjReader, _st: &ObjectHeaderState) -> Result<ObjectKind, DwgError> {
    let name = ctx.read_t()?;
    let (is_xref_ref, is_xref_resolved, is_xref_dep) = if ctx.version <= DwgVersion::R2004 {
        (ctx.read_b()?, ctx.read_bs()?, ctx.read_b()?)
    } else {
        let resolved = ctx.read_bs()?;
        (true, resolved, resolved == 256)
    };
    let _xref = ctx.read_hdl()?;
    let (frozen, mut off, frozen_in_new, locked, plotflag, linewt) =
        if ctx.version < DwgVersion::R2000 {
            (
                ctx.read_b()?,
                ctx.read_b()?,
                ctx.read_b()?,
                ctx.read_b()?,
                true,
                31u8,
            )
        } else {
            let flag0 = ctx.read_bs()? as u16;
            (
                flag0 & 1 != 0,
                flag0 & 2 != 0,
                flag0 & 4 != 0,
                flag0 & 8 != 0,
                flag0 & 16 != 0,
                ((flag0 & 0x03e0) >> 5) as u8,
            )
        };
    let color = ctx.read_cmc()?;
    if ctx.version < DwgVersion::R2000 {
        off |= color.index < 0;
    }
    let flag = (frozen as i16)
        | ((frozen_in_new as i16) << 1)
        | ((locked as i16) << 2)
        | ((is_xref_ref as i16) << 4)
        | (((is_xref_resolved != 0) as i16) << 5)
        | ((is_xref_dep as i16) << 6);
    // handle stream order (ODA spec §20.4.54 LAYER): plotstyle (R2000+), material
    // (R2007+), ltype, visualstyle (R2013+).
    let plotstyle = if ctx.version >= DwgVersion::R2000 {
        ctx.read_hdl()?
    } else {
        None
    };
    let material = if ctx.version >= DwgVersion::R2007 {
        ctx.read_hdl()?
    } else {
        None
    };
    let ltype = ctx.read_hdl()?;
    let visualstyle = if ctx.version >= DwgVersion::R2013 {
        ctx.read_hdl()?
    } else {
        None
    };
    Ok(ObjectKind::Layer(Layer {
        name,
        flag,
        color,
        ltype,
        plotstyle,
        material,
        visualstyle,
        linewt,
        off,
        frozen,
        frozen_in_new,
        locked,
        plotflag,
    }))
}

fn decode_style(ctx: &mut ObjReader, _st: &ObjectHeaderState) -> Result<ObjectKind, DwgError> {
    let name = ctx.read_t()?;
    // COMMON_TABLE_FLAGS xref fields
    if ctx.version <= DwgVersion::R2004 {
        let _is_xref_ref = ctx.read_b()?;
        let _is_xref_resolved = ctx.read_bs()?;
        let _is_xref_dep = ctx.read_b()?;
    } else {
        let _is_xref_resolved = ctx.read_bs()?;
    }
    let _xref = ctx.read_hdl()?;
    let is_shape = ctx.read_b()?;
    let is_vertical = ctx.read_b()?;
    let flag = (is_vertical as i16 * 4) + is_shape as i16;
    let text_size = ctx.read_bd()?;
    let width_factor = ctx.read_bd()?;
    let oblique_angle = ctx.read_bd()?;
    let generation = ctx.read_rc()?;
    let last_height = ctx.read_bd()?;
    let font_file = ctx.read_t()?;
    let bigfont_file = ctx.read_t()?;
    Ok(ObjectKind::Style(Style {
        name,
        flag,
        is_shape,
        is_vertical,
        text_size,
        width_factor,
        oblique_angle,
        generation,
        last_height,
        font_file,
        bigfont_file,
    }))
}

fn decode_ltype(ctx: &mut ObjReader, _st: &ObjectHeaderState) -> Result<ObjectKind, DwgError> {
    let name = ctx.read_t()?;
    if ctx.version <= DwgVersion::R2004 {
        let _is_xref_ref = ctx.read_b()?;
        let _is_xref_resolved = ctx.read_bs()?;
        let _is_xref_dep = ctx.read_b()?;
    } else {
        let _is_xref_resolved = ctx.read_bs()?;
    }
    let _xref = ctx.read_hdl()?;
    let description = ctx.read_t()?;
    let pattern_len = ctx.read_bd()?;
    let alignment = ctx.read_rc()?;
    let numdashes = ctx.read_rc()? as usize;
    let mut dashes = Vec::with_capacity(numdashes);
    for _ in 0..numdashes {
        let length = ctx.read_bd()?;
        let complex_shapecode = ctx.read_bs()?;
        let style = ctx.read_hdl()?;
        let x_offset = ctx.read_rd()?;
        let y_offset = ctx.read_rd()?;
        let scale = ctx.read_bd()?;
        let rotation = ctx.read_bd()?;
        let shape_flag = ctx.read_bs()?;
        dashes.push(LtypeDash {
            length,
            complex_shapecode,
            style,
            x_offset,
            y_offset,
            scale,
            rotation,
            shape_flag,
        });
    }
    let has_strings_area = dashes.iter().any(|d| d.shape_flag & 2 != 0);
    if ctx.version <= DwgVersion::R2004 {
        // strings_area: 256 bytes (UNTIL R_2004)
        for _ in 0..256 {
            let _ = ctx.read_rc()?;
        }
    } else if has_strings_area {
        for _ in 0..512 {
            let _ = ctx.read_rc()?;
        }
    }
    Ok(ObjectKind::Ltype(Ltype {
        name,
        flag: 0,
        description,
        pattern_len,
        alignment,
        dashes,
    }))
}

fn decode_block_header(
    ctx: &mut ObjReader,
    _st: &ObjectHeaderState,
) -> Result<ObjectKind, DwgError> {
    let name = ctx.read_t()?;
    // COMMON_TABLE_FLAGS: UNTIL (R_2004) reads the 3 xref fields; only
    // R2005+ (here R2007+) takes the later branch.
    let (is_xref_ref, is_xref_resolved, is_xref_dep) = if ctx.version <= DwgVersion::R2004 {
        (ctx.read_b()?, ctx.read_bs()?, ctx.read_b()?)
    } else {
        let resolved = ctx.read_bs()?;
        (true, resolved, resolved == 256)
    };
    let _xref = ctx.read_hdl()?;
    let anonymous = ctx.read_b()?;
    let hasattrs = ctx.read_b()?;
    let blkisxref = ctx.read_b()?;
    let xrefoverlaid = ctx.read_b()?;
    let xref_loaded = if ctx.version >= DwgVersion::R2000 {
        ctx.read_b()?
    } else {
        false
    };
    let mut num_owned = 0i32;
    if ctx.version >= DwgVersion::R2004 && !blkisxref && !xrefoverlaid {
        num_owned = ctx.read_bl()?;
    }
    let flag = (anonymous as i16)
        | ((hasattrs as i16) << 1)
        | ((blkisxref as i16) << 2)
        | ((xrefoverlaid as i16) << 3)
        | ((is_xref_ref as i16) << 6)
        | ((is_xref_dep as i16) << 4)
        | ((is_xref_resolved != 0) as i16) << 5;
    let base_pt = ctx.read_3bd()?;
    let xref_pname = ctx.read_t()?;
    let mut num_inserts = 0i32;
    let mut description = String::new();
    if ctx.version >= DwgVersion::R2000 {
        // FIELD_NUM_INSERTS: RC loop while non-zero
        loop {
            let v = ctx.read_rc()?;
            if v == 0 {
                break;
            }
            num_inserts += 1;
        }
        description = ctx.read_t()?;
        let preview_size = ctx.read_bl()?;
        if preview_size < 0 || preview_size as usize > ctx.size {
            return Err(DwgError::InvalidObject {
                handle: ctx.obj_handle,
                msg: "invalid BLOCK_HEADER.preview_size".to_string(),
            });
        }
        for _ in 0..preview_size {
            let _ = ctx.read_rc()?;
        }
    }
    let mut insert_units = 0;
    let mut explodable = false;
    let mut block_scaling = 0;
    if ctx.version >= DwgVersion::R2007 {
        insert_units = ctx.read_bs()?;
        explodable = ctx.read_b()?;
        block_scaling = ctx.read_rc()?;
    }
    // handle stream
    let block_entity = ctx.read_hdl()?;
    let mut first_entity = None;
    let mut last_entity = None;
    let mut entities = Vec::new();
    if ctx.version < DwgVersion::R2004 {
        if !blkisxref && !xrefoverlaid {
            first_entity = ctx.read_hdl()?;
            last_entity = ctx.read_hdl()?;
        }
    } else if (0..0xf00000).contains(&num_owned) {
        entities = ctx.read_hdl_vec(num_owned as usize)?;
    }
    let endblk_entity = ctx.read_hdl()?;
    let mut inserts = Vec::new();
    if ctx.version >= DwgVersion::R2000 && num_inserts > 0 && num_inserts < 0xf00000 {
        inserts = ctx.read_hdl_vec(num_inserts as usize)?;
    }
    let layout = if ctx.version >= DwgVersion::R2000 {
        ctx.read_hdl()?
    } else {
        None
    };
    let _ = (first_entity, last_entity);
    Ok(ObjectKind::BlockHeader(BlockHeader {
        name,
        flag,
        base_pt,
        xref_pname,
        num_inserts,
        description,
        insert_units,
        explodable,
        block_scaling,
        block_entity,
        entities,
        endblk_entity,
        inserts,
        layout,
        anonymous,
        hasattrs,
        blkisxref,
        xrefoverlaid,
        xref_loaded,
    }))
}

fn decode_dictionary(ctx: &mut ObjReader, _st: &ObjectHeaderState) -> Result<ObjectKind, DwgError> {
    let numitems = ctx.read_bl()?;
    let cloning = if ctx.version >= DwgVersion::R2000 {
        ctx.read_bs()?
    } else {
        0
    };
    // ODA spec §20.4.44 DICTIONARY: is_hardowner was added in R13c3; AC1012
    // (R13) has no is_hardowner byte.
    let is_hardowner = if ctx.version > DwgVersion::R13 {
        ctx.read_rc()?
    } else {
        0
    };
    if !(0..=100_000).contains(&numitems) {
        return Err(DwgError::InvalidObject {
            handle: ctx.obj_handle,
            msg: "invalid DICTIONARY.numitems".to_string(),
        });
    }
    let mut texts = Vec::with_capacity(numitems as usize);
    for _i in 0..numitems {
        texts.push(ctx.read_t()?);
    }
    let mut itemhandles = Vec::with_capacity(numitems as usize);
    for _ in 0..numitems {
        // Null handles are kept as 0 so texts and handles stay paired.
        itemhandles.push(ctx.read_hdl()?.unwrap_or(0));
    }
    Ok(ObjectKind::Dictionary(Dictionary {
        numitems,
        cloning,
        is_hardowner,
        texts,
        itemhandles,
    }))
}

// ---------------------------------------------------------------------------
// SOLID / TRACE, 3DFACE, DIMENSION, HATCH, ATTRIB / ATTDEF
// ---------------------------------------------------------------------------

/// SOLID / TRACE (ODA spec §20.4.35 / §20.4.36).
fn decode_solid(
    ctx: &mut ObjReader,
    common: EntityCommon,
    is_trace: bool,
) -> Result<Entity, DwgError> {
    let thickness = ctx.read_bt()?;
    let elevation = ctx.read_bd()?;
    let mut corners = [[0.0f64; 2]; 4];
    for c in &mut corners {
        let (x, y) = ctx.read_2rd()?;
        *c = [x, y];
    }
    let extrusion = ctx.read_be()?;
    let solid = Solid {
        common,
        thickness,
        elevation,
        corners,
        extrusion,
    };
    Ok(if is_trace {
        Entity::Trace(solid)
    } else {
        Entity::Solid(solid)
    })
}

/// 3DFACE (ODA spec §20.4.32).
fn decode_3dface(ctx: &mut ObjReader, common: EntityCommon) -> Result<Entity, DwgError> {
    let corners: [Vec3; 4];
    let invis_flags: i16;
    if ctx.version < DwgVersion::R2000 {
        let c1 = ctx.read_3bd()?;
        let c2 = ctx.read_3bd()?;
        let c3 = ctx.read_3bd()?;
        let c4 = ctx.read_3bd()?;
        corners = [c1, c2, c3, c4];
        invis_flags = ctx.read_bs()?;
    } else {
        let has_no_flags = ctx.read_b()?;
        let z_is_zero = ctx.read_b()?;
        let x = ctx.read_rd()?;
        let y = ctx.read_rd()?;
        let z = if z_is_zero { 0.0 } else { ctx.read_rd()? };
        let c1 = Vec3::new(x, y, z);
        let c2 = ctx.read_3dd(c1)?;
        let c3 = ctx.read_3dd(c2)?;
        let c4 = ctx.read_3dd(c3)?;
        corners = [c1, c2, c3, c4];
        invis_flags = if has_no_flags { 0 } else { ctx.read_bs()? };
    }
    Ok(Entity::Face3D(Face3D {
        common,
        corners,
        invis_flags,
    }))
}

/// DIMENSION (ODA spec §20.4.22 common dimension data + §20.4.23–§20.4.29).
fn decode_dimension(
    ctx: &mut ObjReader,
    common: EntityCommon,
    type_num: u16,
) -> Result<Entity, DwgError> {
    if ctx.version >= DwgVersion::R2010 {
        let _class_version = ctx.read_rc()?;
    }
    let extrusion = ctx.read_3bd()?;
    let (tmx, tmy) = ctx.read_2rd()?;
    let text_midpt = [tmx, tmy];
    let elevation = ctx.read_bd()?;
    let flags1 = ctx.read_rc()?;
    let user_text = ctx.read_t()?;
    let text_rotation = ctx.read_bd()?;
    let horiz_dir = ctx.read_bd()?;
    let ins_scale = ctx.read_3bd()?;
    let ins_rotation = ctx.read_bd()?;
    let mut attachment = 0;
    let mut lspace_style = 0;
    let mut lspace_factor = 1.0;
    let mut act_measurement = 0.0;
    if ctx.version >= DwgVersion::R2000 {
        attachment = ctx.read_bs()?;
        lspace_style = ctx.read_bs()?;
        lspace_factor = ctx.read_bd()?;
        act_measurement = ctx.read_bd()?;
    }
    let mut flip_arrow1 = false;
    let mut flip_arrow2 = false;
    if ctx.version >= DwgVersion::R2007 {
        let _unknown = ctx.read_b()?;
        flip_arrow1 = ctx.read_b()?;
        flip_arrow2 = ctx.read_b()?;
    }
    let (cix, ciy) = ctx.read_2rd()?;
    let clone_ins_pt = [cix, ciy];

    let mut ordinate_flag2 = 0u8;
    let kind = match type_num {
        0x14 => {
            let def_pt = ctx.read_3bd()?;
            let feature_location_pt = ctx.read_3bd()?;
            let leader_endpt = ctx.read_3bd()?;
            ordinate_flag2 = ctx.read_rc()?;
            DimensionKind::Ordinate {
                def_pt,
                feature_location_pt,
                leader_endpt,
                flag2: ordinate_flag2,
            }
        }
        0x15 => {
            let xline1_pt = ctx.read_3bd()?;
            let xline2_pt = ctx.read_3bd()?;
            let def_pt = ctx.read_3bd()?;
            let oblique_angle = ctx.read_bd()?;
            let dim_rotation = ctx.read_bd()?;
            DimensionKind::Linear {
                xline1_pt,
                xline2_pt,
                def_pt,
                oblique_angle,
                dim_rotation,
            }
        }
        0x16 => {
            let xline1_pt = ctx.read_3bd()?;
            let xline2_pt = ctx.read_3bd()?;
            let def_pt = ctx.read_3bd()?;
            let oblique_angle = ctx.read_bd()?;
            DimensionKind::Aligned {
                xline1_pt,
                xline2_pt,
                def_pt,
                oblique_angle,
            }
        }
        0x17 => {
            let def_pt = ctx.read_3bd()?;
            let xline1_pt = ctx.read_3bd()?;
            let xline2_pt = ctx.read_3bd()?;
            let center_pt = ctx.read_3bd()?;
            DimensionKind::Angular3Pt {
                def_pt,
                xline1_pt,
                xline2_pt,
                center_pt,
            }
        }
        0x18 => {
            let (ex, ey) = ctx.read_2rd()?;
            let xline2end_pt = [ex, ey];
            let xline1start_pt = ctx.read_3bd()?;
            let xline1end_pt = ctx.read_3bd()?;
            let xline2start_pt = ctx.read_3bd()?;
            let def_pt = ctx.read_3bd()?;
            DimensionKind::Angular2Ln {
                xline1start_pt,
                xline1end_pt,
                xline2start_pt,
                xline2end_pt,
                def_pt,
            }
        }
        0x19 => {
            let def_pt = ctx.read_3bd()?;
            let first_arc_pt = ctx.read_3bd()?;
            let leader_len = ctx.read_bd()?;
            DimensionKind::Radius {
                def_pt,
                first_arc_pt,
                leader_len,
            }
        }
        0x1a => {
            let first_arc_pt = ctx.read_3bd()?;
            let def_pt = ctx.read_3bd()?;
            let leader_len = ctx.read_bd()?;
            DimensionKind::Diameter {
                first_arc_pt,
                def_pt,
                leader_len,
            }
        }
        _ => {
            return Err(DwgError::InvalidObject {
                handle: ctx.obj_handle,
                msg: "invalid DIMENSION type".to_string(),
            });
        }
    };
    let dimstyle = ctx.read_hdl()?;
    let block = ctx.read_hdl()?;

    // DXF group 70: dimension type bits + flags derived from flags1/flag2.
    let mut flag = flags1 & 0xe0;
    flag = if flags1 & 1 != 0 {
        flag & 0x7f
    } else {
        flag | 0x80
    };
    flag = if flags1 & 2 != 0 {
        flag | 0x20
    } else {
        flag & 0xdf
    };
    let base: u8 = match type_num {
        0x14 => 6,
        0x15 => 0,
        0x16 => 1,
        0x17 => 5,
        0x18 => 2,
        0x19 => 4,
        0x1a => 3,
        _ => 0,
    };
    flag |= base;
    if type_num == 0x14 {
        flag = if ordinate_flag2 & 1 != 0 {
            flag | 0x40
        } else {
            flag & 0xbf
        };
    }
    Ok(Entity::Dimension(Dimension {
        common,
        type_num,
        dim_type: flag as i16,
        extrusion,
        text_midpt,
        elevation,
        user_text,
        text_rotation,
        horiz_dir,
        ins_scale,
        ins_rotation,
        attachment,
        lspace_style,
        lspace_factor,
        act_measurement,
        flip_arrow1,
        flip_arrow2,
        clone_ins_pt,
        kind,
        dimstyle,
        block,
    }))
}

/// HATCH (ODA spec §20.4.75).
fn decode_hatch(ctx: &mut ObjReader, common: EntityCommon) -> Result<Entity, DwgError> {
    if ctx.version >= DwgVersion::R2004 {
        let is_gradient = ctx.read_bl()?;
        let _reserved = ctx.read_bl()?;
        let _gradient_angle = ctx.read_bd()?;
        let _gradient_shift = ctx.read_bd()?;
        let _single_color = ctx.read_bl()?;
        let _gradient_tint = ctx.read_bd()?;
        let num_colors = ctx.read_bl()?;
        if !(0..=1000).contains(&num_colors) {
            return Err(DwgError::InvalidObject {
                handle: ctx.obj_handle,
                msg: "invalid HATCH.num_colors".to_string(),
            });
        }
        if is_gradient == 0 && num_colors != 0 {
            // Real files store the default gradient colours even for a
            // non-gradient hatch; the count is still authoritative.
        }
        for _ in 0..num_colors.max(0) {
            let _shift = ctx.read_bd()?;
            let _color = ctx.read_cmc()?;
        }
        let _gradient_name = ctx.read_t()?;
    }
    let elevation = ctx.read_bd()?;
    let extrusion = ctx.read_3bd()?;
    let name = ctx.read_t()?;
    let solid_fill = ctx.read_b()?;
    let associative = ctx.read_b()?;
    let num_paths = ctx.read_bl()?;
    if !(0..=10_000).contains(&num_paths) {
        return Err(DwgError::InvalidObject {
            handle: ctx.obj_handle,
            msg: "invalid HATCH.num_paths".to_string(),
        });
    }
    let mut paths = Vec::new();
    let mut has_derived = false;
    for _ in 0..num_paths {
        let flag = ctx.read_bl()?;
        if flag & 4 != 0 {
            has_derived = true;
        }
        let mut edges = Vec::new();
        let mut polyline = Vec::new();
        let mut bulges_present = false;
        let mut closed = false;
        if flag & 2 == 0 {
            let num_segs = ctx.read_bl()?;
            if !(0..=10_000).contains(&num_segs) {
                return Err(DwgError::InvalidObject {
                    handle: ctx.obj_handle,
                    msg: "invalid HATCH.num_segs".to_string(),
                });
            }
            for _ in 0..num_segs {
                let curve_type = ctx.read_rc()?;
                match curve_type {
                    1 => {
                        let (x1, y1) = ctx.read_2rd()?;
                        let (x2, y2) = ctx.read_2rd()?;
                        edges.push(HatchEdge::Line {
                            start: [x1, y1],
                            end: [x2, y2],
                        });
                    }
                    2 => {
                        let (cx, cy) = ctx.read_2rd()?;
                        let radius = ctx.read_bd()?;
                        let start_angle = ctx.read_bd()?;
                        let end_angle = ctx.read_bd()?;
                        let ccw = ctx.read_b()?;
                        edges.push(HatchEdge::Arc {
                            center: [cx, cy],
                            radius,
                            start_angle,
                            end_angle,
                            ccw,
                        });
                    }
                    3 => {
                        let (cx, cy) = ctx.read_2rd()?;
                        let (ex, ey) = ctx.read_2rd()?;
                        let ratio = ctx.read_bd()?;
                        let start_angle = ctx.read_bd()?;
                        let end_angle = ctx.read_bd()?;
                        let ccw = ctx.read_b()?;
                        edges.push(HatchEdge::Ellipse {
                            center: [cx, cy],
                            endpoint: [ex, ey],
                            ratio,
                            start_angle,
                            end_angle,
                            ccw,
                        });
                    }
                    4 => {
                        let degree = ctx.read_bl()?;
                        let rational = ctx.read_b()?;
                        let periodic = ctx.read_b()?;
                        let num_knots = ctx.read_bl()?;
                        let num_ctrl = ctx.read_bl()?;
                        if !(0..=10_000).contains(&num_knots) || !(0..=10_000).contains(&num_ctrl) {
                            return Err(DwgError::InvalidObject {
                                handle: ctx.obj_handle,
                                msg: "invalid HATCH spline edge counts".to_string(),
                            });
                        }
                        let mut knots = Vec::with_capacity(num_knots as usize);
                        for _ in 0..num_knots {
                            knots.push(ctx.read_bd()?);
                        }
                        let mut control_points = Vec::with_capacity(num_ctrl as usize);
                        for _ in 0..num_ctrl {
                            let (x, y) = ctx.read_2rd()?;
                            let w = if rational { Some(ctx.read_bd()?) } else { None };
                            control_points.push(([x, y], w));
                        }
                        let mut fit_points = Vec::new();
                        let mut start_tangent = None;
                        let mut end_tangent = None;
                        if ctx.version >= DwgVersion::R2010 {
                            let num_fit = ctx.read_bl()?;
                            if !(0..=10_000).contains(&num_fit) {
                                return Err(DwgError::InvalidObject {
                                    handle: ctx.obj_handle,
                                    msg: "invalid HATCH spline fit points".to_string(),
                                });
                            }
                            for _ in 0..num_fit {
                                let (x, y) = ctx.read_2rd()?;
                                fit_points.push([x, y]);
                            }
                            if num_fit != 0 {
                                let (sx, sy) = ctx.read_2rd()?;
                                let (ex, ey) = ctx.read_2rd()?;
                                start_tangent = Some([sx, sy]);
                                end_tangent = Some([ex, ey]);
                            }
                        }
                        edges.push(HatchEdge::Spline {
                            degree,
                            rational,
                            periodic,
                            knots,
                            control_points,
                            fit_points,
                            start_tangent,
                            end_tangent,
                        });
                    }
                    _ => {
                        return Err(DwgError::InvalidObject {
                            handle: ctx.obj_handle,
                            msg: "invalid HATCH edge type".to_string(),
                        });
                    }
                }
            }
        } else {
            bulges_present = ctx.read_b()?;
            closed = ctx.read_b()?;
            let num_segs = ctx.read_bl()?;
            if !(0..=10_000).contains(&num_segs) {
                return Err(DwgError::InvalidObject {
                    handle: ctx.obj_handle,
                    msg: "invalid HATCH polyline count".to_string(),
                });
            }
            for _ in 0..num_segs {
                let (x, y) = ctx.read_2rd()?;
                let bulge = if bulges_present {
                    Some(ctx.read_bd()?)
                } else {
                    None
                };
                polyline.push(([x, y], bulge));
            }
        }
        let num_boundary = ctx.read_bl()?;
        if !(0..=10_000).contains(&num_boundary) {
            return Err(DwgError::InvalidObject {
                handle: ctx.obj_handle,
                msg: "invalid HATCH.num_boundary_handles".to_string(),
            });
        }
        let boundary_handles = ctx.read_hdl_vec(num_boundary as usize)?;
        paths.push(HatchPath {
            flag,
            bulges_present,
            closed,
            edges,
            polyline,
            boundary_handles,
        });
    }
    let style = ctx.read_bs()?;
    let pattern_type = ctx.read_bs()?;
    let mut angle = 0.0;
    let mut scale_spacing = 1.0;
    let mut double_flag = false;
    let mut pattern_lines = Vec::new();
    if !solid_fill {
        angle = ctx.read_bd()?;
        scale_spacing = ctx.read_bd()?;
        double_flag = ctx.read_b()?;
        let num_deflines = ctx.read_bs()?;
        if !(0..=10_000).contains(&num_deflines) {
            return Err(DwgError::InvalidObject {
                handle: ctx.obj_handle,
                msg: "invalid HATCH.num_deflines".to_string(),
            });
        }
        for _ in 0..num_deflines {
            let line_angle = ctx.read_bd()?;
            let base = [ctx.read_bd()?, ctx.read_bd()?];
            let offset = [ctx.read_bd()?, ctx.read_bd()?];
            let num_dashes = ctx.read_bs()?;
            if !(0..=10_000).contains(&num_dashes) {
                return Err(DwgError::InvalidObject {
                    handle: ctx.obj_handle,
                    msg: "invalid HATCH.num_dashes".to_string(),
                });
            }
            let mut dashes = Vec::with_capacity(num_dashes as usize);
            for _ in 0..num_dashes {
                dashes.push(ctx.read_bd()?);
            }
            pattern_lines.push(HatchPatternLine {
                angle: line_angle,
                base,
                offset,
                dashes,
            });
        }
    }
    let pixel_size = if has_derived { ctx.read_bd()? } else { 0.0 };
    let num_seeds = ctx.read_bl()?;
    if !(0..=10_000).contains(&num_seeds) {
        return Err(DwgError::InvalidObject {
            handle: ctx.obj_handle,
            msg: "invalid HATCH.num_seeds".to_string(),
        });
    }
    let mut seed_points = Vec::with_capacity(num_seeds as usize);
    for _ in 0..num_seeds {
        let (x, y) = ctx.read_2rd()?;
        seed_points.push([x, y]);
    }
    Ok(Entity::Hatch(Hatch {
        common,
        elevation,
        extrusion,
        name,
        solid_fill,
        associative,
        paths,
        style,
        pattern_type,
        angle,
        scale_spacing,
        double_flag,
        pattern_lines,
        pixel_size,
        seed_points,
    }))
}

/// ATTRIB / ATTDEF (ODA spec §20.4.4 / §20.4.5).
fn decode_attribute(
    ctx: &mut ObjReader,
    common: EntityCommon,
    is_attdef: bool,
) -> Result<Entity, DwgError> {
    let (
        elevation,
        ins_pt,
        alignment_pt,
        extrusion,
        thickness,
        oblique_angle,
        rotation,
        height,
        width_factor,
        text_value,
        generation,
        horiz_alignment,
        vert_alignment,
    ) = if ctx.version < DwgVersion::R2000 {
        let elevation = ctx.read_bd()?;
        let (ix, iy) = ctx.read_2rd()?;
        let ins_pt = Vec3::new(ix, iy, 0.0);
        let (ax, ay) = ctx.read_2rd()?;
        let alignment_pt = Vec3::new(ax, ay, 0.0);
        let extrusion = ctx.read_3bd()?;
        let thickness = ctx.read_bd()?;
        let oblique_angle = ctx.read_bd()?;
        let rotation = ctx.read_bd()?;
        let height = ctx.read_bd()?;
        let width_factor = ctx.read_bd()?;
        let text_value = ctx.read_tv()?;
        let generation = ctx.read_bs()?;
        let horiz_alignment = ctx.read_bs()?;
        let vert_alignment = ctx.read_bs()?;
        (
            elevation,
            ins_pt,
            alignment_pt,
            extrusion,
            thickness,
            oblique_angle,
            rotation,
            height,
            width_factor,
            text_value,
            generation,
            horiz_alignment,
            vert_alignment,
        )
    } else {
        let dataflags = ctx.read_rc()?;
        let elevation = if dataflags & 0x01 == 0 {
            ctx.read_rd()?
        } else {
            0.0
        };
        let (ix, iy) = ctx.read_2rd()?;
        let ins_pt = Vec3::new(ix, iy, 0.0);
        let alignment_pt = if dataflags & 0x02 == 0 {
            let (ax, ay) = ctx.read_2dd((ix, iy))?;
            Vec3::new(ax, ay, 0.0)
        } else {
            ins_pt
        };
        let extrusion = ctx.read_be()?;
        let thickness = ctx.read_bt()?;
        let oblique_angle = if dataflags & 0x04 == 0 {
            ctx.read_rd()?
        } else {
            0.0
        };
        let rotation = if dataflags & 0x08 == 0 {
            ctx.read_rd()?
        } else {
            0.0
        };
        let height = ctx.read_rd()?;
        let width_factor = if dataflags & 0x10 == 0 {
            ctx.read_rd()?
        } else {
            1.0
        };
        let text_value = ctx.read_t()?;
        let generation = if dataflags & 0x20 == 0 {
            ctx.read_bs()?
        } else {
            0
        };
        let horiz_alignment = if dataflags & 0x40 == 0 {
            ctx.read_bs()?
        } else {
            0
        };
        let vert_alignment = if dataflags & 0x80 == 0 {
            ctx.read_bs()?
        } else {
            0
        };
        (
            elevation,
            ins_pt,
            alignment_pt,
            extrusion,
            thickness,
            oblique_angle,
            rotation,
            height,
            width_factor,
            text_value,
            generation,
            horiz_alignment,
            vert_alignment,
        )
    };
    let is_locked = if ctx.version >= DwgVersion::R2010 {
        ctx.read_rc()? != 0
    } else {
        false
    };
    let style = ctx.read_hdl()?;
    let mut mtext_type = 1u8;
    if ctx.version >= DwgVersion::R2018 {
        mtext_type = ctx.read_rc()?;
        if mtext_type > 1 {
            return Err(DwgError::InvalidObject {
                handle: ctx.obj_handle,
                msg: "multi-line ATTRIB/ATTDEF not supported".to_string(),
            });
        }
    }
    let tag = ctx.read_t()?;
    let field_length = ctx.read_bs()?;
    let flags = ctx.read_rc()?;
    let lock_position = if ctx.version >= DwgVersion::R2007 {
        ctx.read_b()?
    } else {
        false
    };
    let mut prompt = String::new();
    if is_attdef {
        if ctx.version >= DwgVersion::R2010 {
            let _keep_duplicate_records = ctx.read_rc()?;
        }
        prompt = ctx.read_t()?;
    }
    Ok(Entity::Attribute(Attribute {
        common,
        is_attdef,
        elevation,
        ins_pt,
        alignment_pt,
        extrusion,
        thickness,
        oblique_angle,
        rotation,
        height,
        width_factor,
        text_value,
        generation,
        horiz_alignment,
        vert_alignment,
        style,
        tag,
        prompt,
        flags,
        field_length,
        lock_position,
        is_locked,
        mtext_type,
    }))
}

// ---------------------------------------------------------------------------
// Entity dispatch
// ---------------------------------------------------------------------------

fn decode_entity(
    ctx: &mut ObjReader,
    type_num: u16,
) -> Result<(EntityCommon, Option<u64>, ObjectKind), DwgError> {
    // handle H from data stream (dwg_decode_entity)
    let h = ctx.data.read_h(0)?;
    if h.value == 0 || h.size == 0 {
        return Err(DwgError::InvalidObject {
            handle: ctx.obj_handle,
            msg: "invalid entity handle".to_string(),
        });
    }
    ctx.obj_handle = h.value;
    skip_extended_data(ctx)?;

    let mut st = read_entity_data(ctx)?;
    let owner = read_entity_handles(ctx, &mut st)?;
    let common = st.common.clone();

    let kind = match type_num {
        T_LINE => ObjectKind::Entity(decode_line(ctx, common.clone())?),
        T_CIRCLE => ObjectKind::Entity(decode_circle(ctx, common.clone())?),
        T_ARC => ObjectKind::Entity(decode_arc(ctx, common.clone())?),
        T_POINT => ObjectKind::Entity(decode_point(ctx, common.clone())?),
        T_ELLIPSE => ObjectKind::Entity(decode_ellipse(ctx, common.clone())?),
        T_LWPOLYLINE => ObjectKind::Entity(decode_lwpolyline(ctx, common.clone())?),
        T_POLYLINE_2D => {
            // decode_polyline2d consumes common handles itself; we already
            // consumed them, so reimplement its data + specific handles here.
            let flag = ctx.read_bs()?;
            let curve_type = ctx.read_bs()?;
            let start_width = ctx.read_bd()?;
            let end_width = ctx.read_bd()?;
            let thickness = ctx.read_bt()?;
            let elevation = ctx.read_bd()?;
            let extrusion = ctx.read_be()?;
            let mut num_owned = 0;
            if ctx.version >= DwgVersion::R2004 {
                num_owned = ctx.read_bl()?;
            }
            let mut vertex = Vec::new();
            let mut first_vertex = None;
            let mut last_vertex = None;
            if ctx.version < DwgVersion::R2004 {
                first_vertex = ctx.read_hdl()?;
                last_vertex = ctx.read_hdl()?;
            } else if (0..0xf00000).contains(&num_owned) {
                vertex = ctx.read_hdl_vec(num_owned as usize)?;
            }
            let seqend = ctx.read_hdl()?;
            ObjectKind::Entity(Entity::Polyline2D(Polyline2D {
                common: common.clone(),
                flag,
                curve_type,
                start_width,
                end_width,
                thickness,
                elevation,
                extrusion,
                num_owned,
                vertex,
                first_vertex,
                last_vertex,
                seqend,
            }))
        }
        T_VERTEX_2D => ObjectKind::Entity(decode_vertex2d(ctx, common.clone())?),
        T_TEXT => ObjectKind::Entity(decode_text(ctx, common.clone())?),
        T_MTEXT => ObjectKind::Entity(decode_mtext(ctx, common.clone())?),
        T_INSERT => ObjectKind::Entity(decode_insert(ctx, common.clone())?),
        T_BLOCK => ObjectKind::Entity(decode_block(ctx, common.clone())?),
        T_ENDBLK => ObjectKind::Entity(Entity::EndBlk(EndBlk {
            common: common.clone(),
        })),
        T_SEQEND => ObjectKind::Entity(Entity::SeqEnd(SeqEnd {
            common: common.clone(),
        })),
        T_SPLINE => ObjectKind::Entity(decode_spline(ctx, common.clone())?),
        T_SOLID | T_TRACE => {
            ObjectKind::Entity(decode_solid(ctx, common.clone(), type_num == T_TRACE)?)
        }
        0x1c => ObjectKind::Entity(decode_3dface(ctx, common.clone())?),
        0x14..=0x1a => ObjectKind::Entity(decode_dimension(ctx, common.clone(), type_num)?),
        T_HATCH => ObjectKind::Entity(decode_hatch(ctx, common.clone())?),
        T_ATTRIB | T_ATTDEF => {
            ObjectKind::Entity(decode_attribute(ctx, common.clone(), type_num == T_ATTDEF)?)
        }
        _ => ObjectKind::Unknown {
            type_num,
            name: type_name(type_num).to_string(),
        },
    };
    Ok((common, owner, kind))
}

// ---------------------------------------------------------------------------
// Top-level object decode
// ---------------------------------------------------------------------------

/// Decode a single object at `entry.offset` in `stream`.
fn decode_object_at(
    stream: &[u8],
    entry: HandleEntry,
    version: DwgVersion,
) -> Result<Object, DwgError> {
    let off = entry.offset;
    if off >= stream.len() {
        return Err(DwgError::InvalidObject {
            handle: entry.handle,
            msg: "object offset out of bounds".to_string(),
        });
    }
    let mut head = BitReader::new(&stream[off..], version, 4);
    let size = head.read_ms()?;
    if size <= 0 {
        return Err(DwgError::InvalidObject {
            handle: entry.handle,
            msg: "invalid object size".to_string(),
        });
    }
    let size = size as usize;
    let mut header_bitsize = None;
    if version >= DwgVersion::R2010 {
        let handlestream_size = head.read_umc()?;
        let total_bits = (size * 8) as u64;
        let bitsize = if handlestream_size <= total_bits {
            (total_bits - handlestream_size) as u32
        } else {
            (size * 8) as u32
        };
        header_bitsize = Some(bitsize);
    }
    // ODA spec §20.1/§20.2: the object data stream starts right after the MS
    // object size (and the R2010+ handlestream_size UMC), so the object
    // buffer begins before the object type field.
    let base_byte = head.byte_pos();
    let type_num = if version >= DwgVersion::R2010 {
        head.read_bot()?
    } else {
        head.read_bs()? as u16
    };
    let obj_byte = off + base_byte;
    let bit_offset = head.pos() - base_byte * 8;
    if obj_byte + size > stream.len() {
        return Err(DwgError::InvalidObject {
            handle: entry.handle,
            msg: "object size out of bounds".to_string(),
        });
    }
    let buf = stream[obj_byte..obj_byte + size].to_vec();
    let mut ctx = new_reader(
        &buf,
        version,
        bit_offset,
        entry.handle,
        size,
        4,
        header_bitsize,
    )?;

    let result = (|| -> Result<Object, DwgError> {
        if is_entity_type(type_num) {
            let (_common, owner, kind) = decode_entity(&mut ctx, type_num)?;
            Ok(Object {
                handle: ctx.obj_handle,
                owner,
                back_refs: Vec::new(),
                kind,
            })
        } else {
            let st = read_object_data(&mut ctx, is_control_type(type_num))?;
            let kind = match type_num {
                T_LAYER => decode_layer(&mut ctx, &st)?,
                T_STYLE => decode_style(&mut ctx, &st)?,
                T_LTYPE => decode_ltype(&mut ctx, &st)?,
                T_BLOCK_HEADER => decode_block_header(&mut ctx, &st)?,
                T_DICTIONARY => decode_dictionary(&mut ctx, &st)?,
                _ => ObjectKind::Unknown {
                    type_num,
                    name: type_name(type_num).to_string(),
                },
            };
            let back_refs = match &kind {
                // BLOCK_HEADER.entities are the entities owned by the block
                // (reverse of the children's 330). `inserts` are references to
                // inserts of the block (DXF 331), not owner links, so they are
                // NOT part of BRMR's 350/360 owner lists.
                ObjectKind::BlockHeader(bh) => {
                    let mut v = bh.entities.clone();
                    v.retain(|h| *h != 0);
                    v
                }
                ObjectKind::Dictionary(d) => {
                    d.itemhandles.iter().copied().filter(|h| *h != 0).collect()
                }
                _ => Vec::new(),
            };
            Ok(Object {
                handle: ctx.obj_handle,
                owner: st.owner,
                back_refs,
                kind,
            })
        }
    })()
    .map_err(|e| DwgError::InvalidObject {
        handle: entry.handle,
        msg: format!("{} (type {}): {}", type_name(type_num), type_num, e),
    })?;
    Ok(result)
}

/// Decode all objects of a DWG file into a [`Document`].
pub fn decode_objects(container: &Container, file: &[u8]) -> Result<Document, DwgError> {
    let version = container.version;
    let handles_section =
        container
            .section(&SectionId::Handles)
            .ok_or_else(|| DwgError::InvalidObject {
                handle: 0,
                msg: "missing AcDb:Handles section".to_string(),
            })?;
    let entries = read_handle_map(&handles_section.data)?;

    let owned_objects: Vec<u8>;
    let objects_stream: &[u8] = if version <= DwgVersion::R2000 {
        file
    } else {
        let sec =
            container
                .section(&SectionId::Objects)
                .ok_or_else(|| DwgError::InvalidObject {
                    handle: 0,
                    msg: "missing AcDb:AcDbObjects section".to_string(),
                })?;
        owned_objects = sec.data.clone();
        &owned_objects
    };

    let mut doc = Document::new(version);
    for entry in entries {
        match decode_object_at(objects_stream, entry, version) {
            Ok(obj) => doc.objects.push(obj),
            Err(e) => {
                // No silent fixes: keep the handle visible as an unknown
                // object so the caller can see what failed, and continue with
                // the rest of the file.
                let handle = match &e {
                    DwgError::InvalidObject { handle, .. } if *handle != 0 => *handle,
                    _ => entry.handle,
                };
                doc.objects.push(Object {
                    handle,
                    owner: None,
                    back_refs: Vec::new(),
                    kind: ObjectKind::Unknown {
                        type_num: 0,
                        name: format!("ERROR: {e}"),
                    },
                });
            }
        }
    }
    Ok(doc)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::path::PathBuf;

    /// Load a fixture from `fixtures/` (git-ignored, user-supplied
    /// license-cleared `.dwg` files). Returns `None` when the fixture is absent
    /// so the test skips cleanly.
    fn fixture(name: &str) -> Option<Vec<u8>> {
        let mut p = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        p.push("../../fixtures");
        p.push(name);
        std::fs::read(&p).ok()
    }

    #[test]
    fn decode_all_fixtures() {
        let only = std::env::var("FIXTURE").ok();
        for name in [
            "example_r13.dwg",
            "example_r14.dwg",
            "example_2000.dwg",
            "example_2004.dwg",
            "example_2007.dwg",
            "example_2010.dwg",
            "example_2013.dwg",
            "example_2018.dwg",
        ] {
            if let Some(ref only) = only {
                if !name.contains(only.as_str()) {
                    continue;
                }
            }
            let Some(data) = fixture(name) else {
                continue;
            };
            let doc = crate::decode(&data).unwrap_or_else(|e| panic!("{name}: {e}"));
            let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
            for o in &doc.objects {
                let k = match &o.kind {
                    ObjectKind::Entity(e) => e.dxf_name(),
                    ObjectKind::Layer(_) => "LAYER",
                    ObjectKind::Ltype(_) => "LTYPE",
                    ObjectKind::Style(_) => "STYLE",
                    ObjectKind::BlockHeader(_) => "BLOCK_HEADER",
                    ObjectKind::Dictionary(_) => "DICTIONARY",
                    ObjectKind::Unknown { name, .. } => {
                        if name.starts_with("ERROR") {
                            "ERROR"
                        } else {
                            "OTHER"
                        }
                    }
                };
                *counts.entry(k).or_default() += 1;
            }
            eprintln!("{name}: {} objects {counts:?}", doc.objects.len());
            let errs: Vec<_> = doc
                .objects
                .iter()
                .filter_map(|o| match &o.kind {
                    ObjectKind::Unknown { name, .. } if name.starts_with("ERROR") => {
                        Some(format!("{}: {}", o.handle, name))
                    }
                    _ => None,
                })
                .collect();
            if !errs.is_empty() {
                eprintln!(
                    "  errors ({}): {:?}",
                    errs.len(),
                    &errs[..errs.len().min(8)]
                );
            }
            // Only unsupported class objects (>= 500) may fail to parse.
            assert!(
                errs.iter()
                    .all(|e| e.contains("UNKNOWN (type ") && !e.contains("type 0")),
                "{name}: unexpected decode errors"
            );
            assert!(doc.objects.len() > 100, "{name}: too few objects");
            let entities = doc.entities().count();
            assert!(entities > 10, "{name}: too few entities: {entities}");
        }
    }
}
