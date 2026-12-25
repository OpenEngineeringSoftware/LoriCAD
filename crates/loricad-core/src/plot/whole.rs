//! A whole tab plotted: its objects, placed by its page setup, in the colours
//! and widths of its plot style table.

use super::pens::Pens;
use super::{layout_sheet, model_space, settings, styles};
use super::{PenTable, PlotError, PlotSheet, PlotSpace};
use crate::plot_plan::{validate_plot, within_limits};
use crate::{Document, LayoutId};

/// The Model tab or a layout, as a sheet made with its own page setup.
pub fn plot_sheet(document: &Document, space: PlotSpace) -> Result<PlotSheet, PlotError> {
    plot_sheet_with(document, space, None)
}

/// As [`plot_sheet`], with the plot style table its page setup names when
/// that one comes from a file. Without it only the built-in tables apply.
pub fn plot_sheet_with(
    document: &Document,
    space: PlotSpace,
    table: Option<&PenTable>,
) -> Result<PlotSheet, PlotError> {
    let (sheet, plot) = match space {
        PlotSpace::Model => {
            let plot = document.model_plot();
            validate_plot(plot).map_err(PlotError::Invalid)?;
            (model_space::model_sheet(document)?, plot)
        }
        PlotSpace::Layout(id) => {
            let layout = document.layout(id).ok_or(PlotError::NoLayout)?;
            validate_plot(&layout.plot).map_err(PlotError::Invalid)?;
            (layout_sheet(document, layout)?, &layout.plot)
        }
    };
    let pens = Pens::in_use(table, plot);
    let sheet = settings::apply(sheet, plot, pens.as_ref())?;
    let sheet = styles::coloured(sheet, plot, pens.as_ref());
    if within_limits(&sheet) {
        Ok(sheet)
    } else {
        Err(PlotError::ResourceLimit)
    }
}

/// The layout as paths.
pub fn plot_layout(document: &Document, layout: LayoutId) -> Result<PlotSheet, PlotError> {
    plot_sheet(document, PlotSpace::Layout(layout))
}
