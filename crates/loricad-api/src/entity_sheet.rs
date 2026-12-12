//! The wire form of what belongs to a layout's sheet: which space an object
//! is in, and a viewport's description.

use loricad_core::{LayoutId, Viewport};

use crate::entity::{num, GeometryDto, SpaceDto};
use crate::WireId;

pub(crate) fn geometry(v: &Viewport) -> GeometryDto {
    GeometryDto::Viewport {
        center: v.center.into(),
        width: num(v.width),
        height: num(v.height),
        view_center: v.view_center.into(),
        scale: num(v.scale),
        locked: v.locked,
        on: v.on,
        clipped: v.clip.is_some(),
    }
}

pub fn space_dto(layout: Option<LayoutId>) -> SpaceDto {
    match layout {
        None => SpaceDto::Model,
        Some(id) => SpaceDto::Paper {
            layout_id: WireId(id.0),
        },
    }
}
