//! What the first pass over the objects collects: each supported entity as
//! stored, the tables, and the entities of types not read, all keyed by
//! handle, for the second pass to resolve.

use std::collections::BTreeMap;

use crate::attrib::AttribData;
use crate::entities::{
    ArcData, CircleData, EllipseData, InsertData, LineData, LwPolylineData, PointData,
    Polyline2dData, Polyline3dData, Vertex2dData, Vertex3dData,
};
use crate::handles::DwgHandle;
use crate::spline::SplineData;
use crate::tables::{BlockData, DwgLinetypeDef, LayerData};
use crate::text::{DwgTextStyle, MTextData, TextData};

pub(crate) enum Stored {
    Hatch(Box<crate::hatch::DwgHatch>),
    Point(PointData),
    Line(LineData),
    Face3d(crate::face::Face3dData),
    Polyface(crate::mesh::PolyfaceData),
    FaceRecord([i16; 4]),
    Mesh(crate::mesh::MeshData),
    Circle(CircleData),
    Arc(ArcData),
    Ellipse(EllipseData),
    Spline(SplineData),
    LwPolyline(LwPolylineData),
    Polyline(Polyline2dData),
    Vertex(Vertex2dData),
    Polyline3d(Polyline3dData),
    Vertex3d(Vertex3dData),
    Insert(InsertData),
    Text(TextData),
    Attrib(AttribData),
    Attdef(AttribData),
    MText(MTextData),
}

/// What an entity says about its look, before handles are resolved.
pub(crate) struct Look {
    pub(crate) layer: Option<DwgHandle>,
    pub(crate) color_index: u16,
    pub(crate) true_color: Option<u32>,
    pub(crate) linetype_flags: u8,
    pub(crate) linetype: Option<DwgHandle>,
    pub(crate) linetype_scale: f64,
    pub(crate) lineweight: u8,
    pub(crate) invisible: bool,
}

pub(crate) struct Record {
    pub(crate) look: Look,
    pub(crate) stored: Stored,
}

/// Everything decoded in the first pass.
#[derive(Default)]
pub(crate) struct Pass {
    pub(crate) layers: BTreeMap<DwgHandle, LayerData>,
    pub(crate) linetypes: BTreeMap<DwgHandle, DwgLinetypeDef>,
    pub(crate) blocks: BTreeMap<DwgHandle, BlockData>,
    pub(crate) styles: BTreeMap<DwgHandle, DwgTextStyle>,
    pub(crate) records: BTreeMap<DwgHandle, Record>,
    pub(crate) groups: BTreeMap<DwgHandle, crate::DwgGroup>,
    pub(crate) group_names: BTreeMap<DwgHandle, String>,
    pub(crate) group_tree_handle: Option<DwgHandle>,
    pub(crate) group_trees: BTreeMap<DwgHandle, Vec<crate::groups::GroupLink>>,
    /// Before R2004, the entity after each one (see `crate::chain`).
    pub(crate) next: BTreeMap<DwgHandle, Option<DwgHandle>>,
    /// Entities of types not supported, by DXF name.
    pub(crate) others: BTreeMap<DwgHandle, String>,
}
