//! A layout viewport in the native file: an object of its sheet, so it is
//! stored with the drawing's objects (its layout is the object's).

use loricad_core::{EntityId, LayerId, Viewport};
use serde::{Deserialize, Serialize};

use super::entity::{from_point, invalid, PointDto};
use crate::FileError;

#[derive(Serialize, Deserialize)]
pub(super) struct ViewportDto {
    center: PointDto,
    width: f64,
    height: f64,
    view_center: PointDto,
    /// Paper millimetres per model unit.
    scale: f64,
    locked: bool,
    on: bool,
    /// Layers frozen in this viewport only.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    frozen: Vec<u64>,
    /// The coordinate system used through this viewport (none: the world's).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ccs: Option<super::ccs::CcsDto>,
    /// How far the view turns model space, in radians counter-clockwise.
    #[serde(default, skip_serializing_if = "is_zero")]
    twist: f64,
    /// The id of the sheet object whose shape the window takes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    clip: Option<u64>,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

impl ViewportDto {
    pub(super) fn of(v: &Viewport) -> Self {
        Self {
            center: [v.center.x, v.center.y],
            width: v.width,
            height: v.height,
            view_center: [v.view_center.x, v.view_center.y],
            scale: v.scale,
            locked: v.locked,
            on: v.on,
            frozen: v.frozen.iter().map(|l| l.0).collect(),
            ccs: super::ccs::CcsDto::unless_world(v.ccs),
            twist: v.twist,
            clip: v.clip.map(|id| id.0),
        }
    }

    /// The viewport, refusing one with no usable size or scale.
    pub(super) fn to_viewport(&self) -> Result<Viewport, FileError> {
        let viewport = Viewport {
            center: from_point(self.center)?,
            width: self.width,
            height: self.height,
            view_center: from_point(self.view_center)?,
            scale: self.scale,
            locked: self.locked,
            on: self.on,
            frozen: sorted_layers(&self.frozen),
            ccs: match &self.ccs {
                Some(ccs) => (*ccs).read()?,
                None => loricad_core::Ccs::WORLD,
            },
            twist: self.twist.rem_euclid(std::f64::consts::TAU),
            clip: self.clip.map(EntityId),
        };
        if !viewport.is_valid() {
            return invalid("a viewport has no usable size or scale".to_owned());
        }
        Ok(viewport)
    }
}

/// A file's frozen-layer list, sorted and without repeats.
pub(super) fn sorted_layers(ids: &[u64]) -> Vec<LayerId> {
    let mut layers: Vec<_> = ids.iter().map(|l| LayerId(*l)).collect();
    layers.sort_unstable();
    layers.dedup();
    layers
}
