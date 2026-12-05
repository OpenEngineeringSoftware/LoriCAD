use crate::error::DwgError;
use crate::handles::DwgHandle;
use crate::lineweight::{lineweight, DwgLineweight};
use crate::pass::{Look, Pass};
use crate::report::{Degradation, ImportReport};

use super::{invalid, DwgColor, DwgLinetype};

pub(crate) fn table_color(c: &crate::common::TableColor) -> DwgColor {
    if let Some(rgb) = c.true_color() {
        return DwgColor::True((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8);
    }
    DwgColor::Aci(c.aci().unwrap_or(7))
}

/// The look of one entity with every handle resolved.
pub(super) fn attributes(
    handle: DwgHandle,
    look: &Look,
    pass: &Pass,
    report: &mut ImportReport,
) -> Result<(DwgHandle, DwgColor, DwgLinetype, DwgLineweight), DwgError> {
    let layer = look
        .layer
        .filter(|l| pass.layers.contains_key(l))
        .ok_or_else(|| invalid(handle))?;
    let color = match (look.true_color, look.color_index) {
        (Some(rgb), _) => DwgColor::True((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8),
        (None, 256) => DwgColor::ByLayer,
        (None, 0 | 257) => DwgColor::ByBlock,
        (None, i) if i <= 255 => DwgColor::Aci(i as u8),
        (None, _) => DwgColor::ByLayer,
    };
    let linetype = match look.linetype_flags {
        1 => DwgLinetype::ByBlock,
        2 => DwgLinetype::Named("Continuous".to_owned()),
        3 => match look.linetype.and_then(|h| pass.linetypes.get(&h)) {
            Some(l) if l.name.eq_ignore_ascii_case("bylayer") => DwgLinetype::ByLayer,
            Some(l) if l.name.eq_ignore_ascii_case("byblock") => DwgLinetype::ByBlock,
            Some(l) => DwgLinetype::Named(l.name.clone()),
            None => {
                report.degrade(Degradation::MissingLinetype);
                DwgLinetype::ByLayer
            }
        },
        _ => DwgLinetype::ByLayer,
    };
    let weight = lineweight(look.lineweight);
    Ok((layer, color, linetype, weight))
}
