// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (C) 2026 Cognivyn Infrasys LLP and contributors
//
// This file is part of cad-bridge (MIT OR Apache-2.0).
// See NOTICE and docs/provenance.md for project provenance.

//! Document DOM: decoded entities, table records and objects.

use crate::color::CmColor;
use crate::version::DwgVersion;

/// A 3D point / vector.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vec3 {
    /// X coordinate.
    pub x: f64,
    /// Y coordinate.
    pub y: f64,
    /// Z coordinate.
    pub z: f64,
}

impl Vec3 {
    /// Construct a point.
    pub const fn new(x: f64, y: f64, z: f64) -> Self {
        Vec3 { x, y, z }
    }
}

/// Common fields of every graphical entity (ODA spec §20.4.1 Common Entity
/// Data and §20.4.2 Common Entity Handle Data).
#[derive(Debug, Clone, PartialEq)]
pub struct EntityCommon {
    /// Layer handle (330-style reference, resolved to an absolute handle).
    pub layer: Option<u64>,
    /// Linetype handle when `ltype_flags == 3`.
    pub ltype: Option<u64>,
    /// Colour (ENC on R2004+, CMC before).
    pub color: CmColor,
    /// Lineweight byte (0–31, 29 = ByLayer). R13/R14 default to 29.
    pub lineweight: u8,
    /// Invisible flag (DXF group 60).
    pub invisible: i16,
    /// Linetype scale (DXF group 48).
    pub ltype_scale: f64,
    /// Entity mode: 0 = owned by ownerhandle, 1 = paper space, 2 = model space.
    pub entmode: u8,
    /// `ltype_flags` (0 ByLayer, 1 ByBlock, 2 Continuous, 3 handle).
    pub ltype_flags: u8,
    /// `plotstyle_flags` (3 = handle present).
    pub plotstyle_flags: u8,
    /// `material_flags` (R2007+; 3 = handle present).
    pub material_flags: u8,
    /// `shadow_flags` (R2007+; 3 = handle present).
    pub shadow_flags: u8,
    /// True when `entmode == 0` (owner handle read from the handle stream).
    pub has_owner_handle: bool,
}

impl Default for EntityCommon {
    fn default() -> Self {
        EntityCommon {
            layer: None,
            ltype: None,
            color: CmColor::default(),
            lineweight: 29, // ByLayer
            invisible: 0,
            ltype_scale: 1.0,
            entmode: 0,
            ltype_flags: 0,
            plotstyle_flags: 0,
            material_flags: 0,
            shadow_flags: 0,
            has_owner_handle: false,
        }
    }
}

/// `LINE` entity.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    /// Common entity fields.
    pub common: EntityCommon,
    /// Start point (DXF 10).
    pub start: Vec3,
    /// End point (DXF 11).
    pub end: Vec3,
    /// Thickness (DXF 39).
    pub thickness: f64,
    /// Extrusion direction (DXF 210).
    pub extrusion: Vec3,
}

/// `CIRCLE` entity.
#[derive(Debug, Clone, PartialEq)]
pub struct Circle {
    /// Common entity fields.
    pub common: EntityCommon,
    /// Center (DXF 10).
    pub center: Vec3,
    /// Radius (DXF 40).
    pub radius: f64,
    /// Thickness (DXF 39).
    pub thickness: f64,
    /// Extrusion direction (DXF 210).
    pub extrusion: Vec3,
}

/// `ARC` entity.
#[derive(Debug, Clone, PartialEq)]
pub struct Arc {
    /// Common entity fields.
    pub common: EntityCommon,
    /// Center (DXF 10).
    pub center: Vec3,
    /// Radius (DXF 40).
    pub radius: f64,
    /// Thickness (DXF 39).
    pub thickness: f64,
    /// Extrusion direction (DXF 210).
    pub extrusion: Vec3,
    /// Start angle in radians (DXF 50).
    pub start_angle: f64,
    /// End angle in radians (DXF 51).
    pub end_angle: f64,
}

/// `LWPOLYLINE` entity.
#[derive(Debug, Clone, PartialEq)]
pub struct LwPolyline {
    /// Common entity fields.
    pub common: EntityCommon,
    /// Flags (DXF 70): 1 extrusion, 2 thickness, 4 const width, 8 elevation,
    /// 16 bulges, 32 widths, 256 plinegen, 512 closed, 1024 vertex ids.
    pub flag: i16,
    /// Constant width (DXF 43).
    pub const_width: f64,
    /// Elevation (DXF 38).
    pub elevation: f64,
    /// Thickness (DXF 39).
    pub thickness: f64,
    /// Extrusion direction (DXF 210).
    pub extrusion: Vec3,
    /// Vertices (DXF 10, 20).
    pub points: Vec<[f64; 2]>,
    /// Bulges per vertex (DXF 42).
    pub bulges: Vec<f64>,
    /// Start/end widths per vertex (DXF 40/41).
    pub widths: Vec<[f64; 2]>,
    /// Vertex ids (R2010+, DXF 91).
    pub vertexids: Vec<i32>,
}

/// `POLYLINE` (2D) entity.
#[derive(Debug, Clone, PartialEq)]
pub struct Polyline2D {
    /// Common entity fields.
    pub common: EntityCommon,
    /// Flags (DXF 70).
    pub flag: i16,
    /// Curve type (DXF 75).
    pub curve_type: i16,
    /// Start width (DXF 40).
    pub start_width: f64,
    /// End width (DXF 41).
    pub end_width: f64,
    /// Thickness (DXF 39).
    pub thickness: f64,
    /// Elevation.
    pub elevation: f64,
    /// Extrusion direction (DXF 210).
    pub extrusion: Vec3,
    /// Number of owned vertices (R2004+).
    pub num_owned: i32,
    /// Vertex handles (R2004+).
    pub vertex: Vec<u64>,
    /// First vertex handle (R13–R2000).
    pub first_vertex: Option<u64>,
    /// Last vertex handle (R13–R2000).
    pub last_vertex: Option<u64>,
    /// SEQEND handle.
    pub seqend: Option<u64>,
}

/// `VERTEX_2D` entity.
#[derive(Debug, Clone, PartialEq)]
pub struct Vertex2D {
    /// Common entity fields.
    pub common: EntityCommon,
    /// Flags (DXF 70).
    pub flag: u8,
    /// Point (DXF 10).
    pub point: Vec3,
    /// Start width (DXF 40).
    pub start_width: f64,
    /// End width (DXF 41).
    pub end_width: f64,
    /// Bulge (DXF 42).
    pub bulge: f64,
    /// Tangent direction (DXF 50).
    pub tangent_dir: f64,
    /// Vertex id (R2010+, DXF 91).
    pub id: i32,
}

/// `TEXT` entity.
#[derive(Debug, Clone, PartialEq)]
pub struct Text {
    /// Common entity fields.
    pub common: EntityCommon,
    /// Elevation.
    pub elevation: f64,
    /// Insertion point (DXF 10).
    pub ins_pt: Vec3,
    /// Alignment point (DXF 11).
    pub alignment_pt: Vec3,
    /// Extrusion direction (DXF 210).
    pub extrusion: Vec3,
    /// Thickness (DXF 39).
    pub thickness: f64,
    /// Oblique angle in radians (DXF 51).
    pub oblique_angle: f64,
    /// Rotation in radians (DXF 50).
    pub rotation: f64,
    /// Text height (DXF 40).
    pub height: f64,
    /// Width factor (DXF 41).
    pub width_factor: f64,
    /// Text value (DXF 1).
    pub text_value: String,
    /// Text generation flags (DXF 71).
    pub generation: i16,
    /// Horizontal alignment (DXF 72).
    pub horiz_alignment: i16,
    /// Vertical alignment (DXF 73).
    pub vert_alignment: i16,
    /// Text style handle (DXF 7).
    pub style: Option<u64>,
}

/// `MTEXT` entity.
#[derive(Debug, Clone, PartialEq)]
pub struct MText {
    /// Common entity fields.
    pub common: EntityCommon,
    /// Insertion point (DXF 10).
    pub ins_pt: Vec3,
    /// Extrusion direction (DXF 210).
    pub extrusion: Vec3,
    /// X-axis direction (DXF 11).
    pub x_axis_dir: Vec3,
    /// Reference rectangle width (DXF 41).
    pub rect_width: f64,
    /// Reference rectangle height (R2007+, DXF 46).
    pub rect_height: f64,
    /// Text height (DXF 40).
    pub text_height: f64,
    /// Attachment point (DXF 71).
    pub attachment: i16,
    /// Flow direction (DXF 72).
    pub flow_dir: i16,
    /// Extents height.
    pub extents_height: f64,
    /// Extents width.
    pub extents_width: f64,
    /// Text (DXF 1/3).
    pub text: String,
    /// Text style handle (DXF 7).
    pub style: Option<u64>,
    /// Line spacing style (DXF 73).
    pub linespace_style: i16,
    /// Line spacing factor (DXF 44).
    pub linespace_factor: f64,
    /// Background fill flags (DXF 90).
    pub bg_fill_flag: i32,
    /// Background scale factor (DXF 45).
    pub bg_fill_scale: f64,
    /// Background colour (DXF 63).
    pub bg_fill_color: CmColor,
    /// Background transparency (DXF 441).
    pub bg_fill_trans: i32,
}

/// `INSERT` entity.
#[derive(Debug, Clone, PartialEq)]
pub struct Insert {
    /// Common entity fields.
    pub common: EntityCommon,
    /// Insertion point (DXF 10).
    pub ins_pt: Vec3,
    /// Scale factors (DXF 41/42/43).
    pub scale: Vec3,
    /// Rotation in radians (DXF 50).
    pub rotation: f64,
    /// Extrusion direction (DXF 210).
    pub extrusion: Vec3,
    /// Has attributes (DXF 66).
    pub has_attribs: bool,
    /// Number of owned attributes (R2004+).
    pub num_owned: i32,
    /// Block header handle (DXF 2).
    pub block_header: Option<u64>,
    /// Attribute handles (R2004+).
    pub attribs: Vec<u64>,
    /// First attribute (R13–R2000).
    pub first_attrib: Option<u64>,
    /// Last attribute (R13–R2000).
    pub last_attrib: Option<u64>,
    /// SEQEND handle.
    pub seqend: Option<u64>,
}

/// `BLOCK` entity.
#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    /// Common entity fields.
    pub common: EntityCommon,
    /// Block name (DXF 2).
    pub name: String,
}

/// `ENDBLK` entity.
#[derive(Debug, Clone, PartialEq)]
pub struct EndBlk {
    /// Common entity fields.
    pub common: EntityCommon,
}

/// `SEQEND` entity.
#[derive(Debug, Clone, PartialEq)]
pub struct SeqEnd {
    /// Common entity fields.
    pub common: EntityCommon,
}

/// `POINT` entity.
#[derive(Debug, Clone, PartialEq)]
pub struct Point {
    /// Common entity fields.
    pub common: EntityCommon,
    /// X (DXF 10).
    pub x: f64,
    /// Y (DXF 20).
    pub y: f64,
    /// Z (DXF 30).
    pub z: f64,
    /// Thickness (DXF 39).
    pub thickness: f64,
    /// Extrusion direction (DXF 210).
    pub extrusion: Vec3,
    /// X axis angle (DXF 50).
    pub x_ang: f64,
}

/// `ELLIPSE` entity.
#[derive(Debug, Clone, PartialEq)]
pub struct Ellipse {
    /// Common entity fields.
    pub common: EntityCommon,
    /// Center (DXF 10).
    pub center: Vec3,
    /// Major axis endpoint relative to center (DXF 11).
    pub sm_axis: Vec3,
    /// Extrusion direction (DXF 210).
    pub extrusion: Vec3,
    /// Axis ratio (DXF 40).
    pub axis_ratio: f64,
    /// Start angle in radians (DXF 41).
    pub start_angle: f64,
    /// End angle in radians (DXF 42).
    pub end_angle: f64,
}

/// `SPLINE` entity.
#[derive(Debug, Clone, PartialEq)]
pub struct Spline {
    /// Common entity fields.
    pub common: EntityCommon,
    /// Scenario (1 = spline, 2 = bezier).
    pub scenario: i32,
    /// Degree (DXF 71).
    pub degree: i32,
    /// Rational flag.
    pub rational: bool,
    /// Closed flag.
    pub closed: bool,
    /// Periodic flag.
    pub periodic: bool,
    /// Weighted control points.
    pub weighted: bool,
    /// Knot tolerance (DXF 42).
    pub knot_tol: f64,
    /// Control point tolerance (DXF 43).
    pub ctrl_tol: f64,
    /// Fit tolerance (DXF 44).
    pub fit_tol: f64,
    /// Knot vector (DXF 40).
    pub knots: Vec<f64>,
    /// Control points (x, y, z, w) (DXF 10/41).
    pub ctrl_pts: Vec<[f64; 4]>,
    /// Fit points (DXF 11).
    pub fit_pts: Vec<Vec3>,
    /// Beginning tangent (DXF 12).
    pub beg_tan_vec: Vec3,
    /// End tangent (DXF 13).
    pub end_tan_vec: Vec3,
}

/// One dash of an `LTYPE` pattern.
#[derive(Debug, Clone, PartialEq)]
pub struct LtypeDash {
    /// Dash length (DXF 49).
    pub length: f64,
    /// Complex shape code (DXF 75).
    pub complex_shapecode: i16,
    /// Shape style handle (DXF 340).
    pub style: Option<u64>,
    /// X offset (DXF 44).
    pub x_offset: f64,
    /// Y offset (DXF 45).
    pub y_offset: f64,
    /// Scale (DXF 46).
    pub scale: f64,
    /// Rotation (DXF 50).
    pub rotation: f64,
    /// Shape flag (DXF 74).
    pub shape_flag: i16,
}

/// `LAYER` table record.
#[derive(Debug, Clone, PartialEq)]
pub struct Layer {
    /// Layer name (DXF 2).
    pub name: String,
    /// DXF flags (DXF 70).
    pub flag: i16,
    /// Colour (DXF 62 + 420).
    pub color: CmColor,
    /// Linetype handle (DXF 6).
    pub ltype: Option<u64>,
    /// Plotstyle handle (DXF 390).
    pub plotstyle: Option<u64>,
    /// Material handle (DXF 347).
    pub material: Option<u64>,
    /// Visualstyle handle (R2013+, DXF 348).
    pub visualstyle: Option<u64>,
    /// Lineweight byte (DXF 370).
    pub linewt: u8,
    /// Off flag (from `flag0` bit 2).
    pub off: bool,
    /// Frozen flag.
    pub frozen: bool,
    /// Frozen in new viewports.
    pub frozen_in_new: bool,
    /// Locked flag.
    pub locked: bool,
    /// Plot flag.
    pub plotflag: bool,
}

/// `LTYPE` table record.
#[derive(Debug, Clone, PartialEq)]
pub struct Ltype {
    /// Linetype name (DXF 2).
    pub name: String,
    /// Flags (DXF 70).
    pub flag: i16,
    /// Description (DXF 3).
    pub description: String,
    /// Pattern length (DXF 40).
    pub pattern_len: f64,
    /// Alignment (DXF 72).
    pub alignment: u8,
    /// Dash definitions.
    pub dashes: Vec<LtypeDash>,
}

/// `STYLE` table record.
#[derive(Debug, Clone, PartialEq)]
pub struct Style {
    /// Style name (DXF 2).
    pub name: String,
    /// Flags (DXF 70).
    pub flag: i16,
    /// Shape file flag.
    pub is_shape: bool,
    /// Vertical text flag.
    pub is_vertical: bool,
    /// Fixed text height (DXF 40).
    pub text_size: f64,
    /// Width factor (DXF 41).
    pub width_factor: f64,
    /// Oblique angle (DXF 50).
    pub oblique_angle: f64,
    /// Generation flags (DXF 71).
    pub generation: u8,
    /// Last height used (DXF 42).
    pub last_height: f64,
    /// Font file (DXF 3).
    pub font_file: String,
    /// Bigfont file (DXF 4).
    pub bigfont_file: String,
}

/// `BLOCK_HEADER` (DXF `BLOCK_RECORD`).
#[derive(Debug, Clone, PartialEq)]
pub struct BlockHeader {
    /// Block name (DXF 2).
    pub name: String,
    /// Block flags (DXF 70).
    pub flag: i16,
    /// Base point (DXF 10).
    pub base_pt: Vec3,
    /// Xref path name (DXF 1).
    pub xref_pname: String,
    /// Number of inserts.
    pub num_inserts: i32,
    /// Description (DXF 4).
    pub description: String,
    /// Insert units (R2007+, DXF 70).
    pub insert_units: i16,
    /// Explodable flag (R2007+).
    pub explodable: bool,
    /// Block scaling (R2007+).
    pub block_scaling: u8,
    /// BLOCK entity handle.
    pub block_entity: Option<u64>,
    /// Owned entity handles (R2004+).
    pub entities: Vec<u64>,
    /// ENDBLK entity handle.
    pub endblk_entity: Option<u64>,
    /// Insert handles.
    pub inserts: Vec<u64>,
    /// Layout handle (DXF 340).
    pub layout: Option<u64>,
    /// Anonymous flag.
    pub anonymous: bool,
    /// Has attributes flag.
    pub hasattrs: bool,
    /// Xref flag.
    pub blkisxref: bool,
    /// Xref overlaid flag.
    pub xrefoverlaid: bool,
    /// Xref loaded flag (R2000+).
    pub xref_loaded: bool,
}

/// `DICTIONARY` object.
#[derive(Debug, Clone, PartialEq)]
pub struct Dictionary {
    /// Number of items.
    pub numitems: i32,
    /// Cloning flag (DXF 281).
    pub cloning: i16,
    /// Hard-owner flag (DXF 280).
    pub is_hardowner: u8,
    /// Entry names (DXF 3).
    pub texts: Vec<String>,
    /// Entry handles (DXF 350/360).
    pub itemhandles: Vec<u64>,
}

/// Entity payload.
#[derive(Debug, Clone, PartialEq)]
pub enum Entity {
    /// `LINE`
    Line(Line),
    /// `CIRCLE`
    Circle(Circle),
    /// `ARC`
    Arc(Arc),
    /// `LWPOLYLINE`
    LwPolyline(LwPolyline),
    /// `POLYLINE` 2D
    Polyline2D(Polyline2D),
    /// `VERTEX_2D`
    Vertex2D(Vertex2D),
    /// `TEXT`
    Text(Text),
    /// `MTEXT`
    MText(MText),
    /// `INSERT`
    Insert(Insert),
    /// `BLOCK`
    Block(Block),
    /// `ENDBLK`
    EndBlk(EndBlk),
    /// `SEQEND`
    SeqEnd(SeqEnd),
    /// `POINT`
    Point(Point),
    /// `ELLIPSE`
    Ellipse(Ellipse),
    /// `SPLINE`
    Spline(Spline),
}

impl Entity {
    /// Common fields of the entity.
    pub fn common(&self) -> &EntityCommon {
        match self {
            Entity::Line(e) => &e.common,
            Entity::Circle(e) => &e.common,
            Entity::Arc(e) => &e.common,
            Entity::LwPolyline(e) => &e.common,
            Entity::Polyline2D(e) => &e.common,
            Entity::Vertex2D(e) => &e.common,
            Entity::Text(e) => &e.common,
            Entity::MText(e) => &e.common,
            Entity::Insert(e) => &e.common,
            Entity::Block(e) => &e.common,
            Entity::EndBlk(e) => &e.common,
            Entity::SeqEnd(e) => &e.common,
            Entity::Point(e) => &e.common,
            Entity::Ellipse(e) => &e.common,
            Entity::Spline(e) => &e.common,
        }
    }

    /// Mutable common fields of the entity.
    pub fn common_mut(&mut self) -> &mut EntityCommon {
        match self {
            Entity::Line(e) => &mut e.common,
            Entity::Circle(e) => &mut e.common,
            Entity::Arc(e) => &mut e.common,
            Entity::LwPolyline(e) => &mut e.common,
            Entity::Polyline2D(e) => &mut e.common,
            Entity::Vertex2D(e) => &mut e.common,
            Entity::Text(e) => &mut e.common,
            Entity::MText(e) => &mut e.common,
            Entity::Insert(e) => &mut e.common,
            Entity::Block(e) => &mut e.common,
            Entity::EndBlk(e) => &mut e.common,
            Entity::SeqEnd(e) => &mut e.common,
            Entity::Point(e) => &mut e.common,
            Entity::Ellipse(e) => &mut e.common,
            Entity::Spline(e) => &mut e.common,
        }
    }

    /// DXF record name (`LINE`, `CIRCLE`, …).
    pub fn dxf_name(&self) -> &'static str {
        match self {
            Entity::Line(_) => "LINE",
            Entity::Circle(_) => "CIRCLE",
            Entity::Arc(_) => "ARC",
            Entity::LwPolyline(_) => "LWPOLYLINE",
            Entity::Polyline2D(_) => "POLYLINE",
            Entity::Vertex2D(_) => "VERTEX",
            Entity::Text(_) => "TEXT",
            Entity::MText(_) => "MTEXT",
            Entity::Insert(_) => "INSERT",
            Entity::Block(_) => "BLOCK",
            Entity::EndBlk(_) => "ENDBLK",
            Entity::SeqEnd(_) => "SEQEND",
            Entity::Point(_) => "POINT",
            Entity::Ellipse(_) => "ELLIPSE",
            Entity::Spline(_) => "SPLINE",
        }
    }
}

/// Typed payload of a decoded object.
#[derive(Debug, Clone, PartialEq)]
pub enum ObjectKind {
    /// A graphical entity.
    Entity(Entity),
    /// `LAYER` table record.
    Layer(Layer),
    /// `LTYPE` table record.
    Ltype(Ltype),
    /// `STYLE` table record.
    Style(Style),
    /// `BLOCK_HEADER` record.
    BlockHeader(BlockHeader),
    /// `DICTIONARY` object.
    Dictionary(Dictionary),
    /// Unimplemented or unknown object type (kept for handle/owner graph).
    Unknown {
        /// Numeric DWG type.
        type_num: u16,
        /// DXF name if known.
        name: String,
    },
}

/// One decoded DWG object.
#[derive(Debug, Clone, PartialEq)]
pub struct Object {
    /// Object handle (absolute value).
    pub handle: u64,
    /// Owner handle (`330`). `None` when the raw value is 0 or absent, so
    /// BRMR can distinguish "absent" from "explicitly 0".
    pub owner: Option<u64>,
    /// Back-references listed by this object as a parent: `350` (soft owner)
    /// and `360` (hard owner) handles.
    pub back_refs: Vec<u64>,
    /// Typed payload.
    pub kind: ObjectKind,
}

impl Object {
    /// Common entity fields when this object is an entity.
    pub fn entity_common(&self) -> Option<&EntityCommon> {
        match &self.kind {
            ObjectKind::Entity(e) => Some(e.common()),
            _ => None,
        }
    }
}

/// Decoded document.
#[derive(Debug, Clone, Default)]
pub struct Document {
    /// Source DWG version.
    pub version: Option<DwgVersion>,
    /// All decoded objects in object-map order.
    pub objects: Vec<Object>,
}

impl Document {
    /// Create an empty document for a version.
    pub fn new(version: DwgVersion) -> Self {
        Document {
            version: Some(version),
            objects: Vec::new(),
        }
    }

    /// Iterate over entities.
    pub fn entities(&self) -> impl Iterator<Item = (&Object, &Entity)> {
        self.objects.iter().filter_map(|o| match &o.kind {
            ObjectKind::Entity(e) => Some((o, e)),
            _ => None,
        })
    }
}
