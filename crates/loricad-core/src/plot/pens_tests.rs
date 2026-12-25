use super::*;
use crate::plot::{plot_sheet_with, FillRole, PlotSpace};
use crate::{Attr, Attributes, Color, Document, Entity, LayerId, Lineweight, Point};

const RED: Color = Color::Rgb(255, 0, 0);
const YELLOW: Color = Color::Rgb(255, 255, 0);
/// No AutoCAD number has this shade.
const OWN: Color = Color::Rgb(200, 30, 31);

fn table(changed: &[(u8, PenStyle)]) -> PenTable {
    let mut pens = vec![PenStyle::OBJECT; 255];
    for (number, style) in changed {
        pens[usize::from(*number) - 1] = *style;
    }
    PenTable::new(pens, false)
}

fn printed(color: [u8; 3]) -> PenStyle {
    PenStyle {
        color: Some(color),
        ..PenStyle::OBJECT
    }
}

/// A line 0.25 mm wide in each colour, on the Model tab and on a layout.
fn drawing(colours: &[Color]) -> (Document, PlotSpace) {
    let mut doc = Document::default();
    let (layout, _) = doc.add_new_layout("A", 297.0, 210.0);
    for space in [Some(layout), None] {
        doc.set_active_layout(space);
        for (i, colour) in colours.iter().enumerate() {
            let mut attrs = Attributes::on_layer(LayerId::DEFAULT);
            attrs.color = Attr::Set(*colour);
            attrs.lineweight = Attr::Set(Lineweight(25));
            let y = 20.0 + i as f64;
            let (start, end) = (Point::new(20.0, y), Point::new(60.0, y));
            doc.add_with(Entity::Line { start, end }, attrs);
        }
    }
    (doc, PlotSpace::Layout(layout))
}

/// The colour and width of each line of the Model tab's plot.
fn plotted(doc: &Document, table: &PenTable) -> Vec<([u8; 3], f64)> {
    let sheet = plot_sheet_with(doc, PlotSpace::Model, Some(table)).unwrap();
    sheet.paths.iter().map(|p| (p.rgb, p.width)).collect()
}

#[test]
fn each_colour_number_takes_its_pens_colour_and_width() {
    let (doc, layout) = drawing(&[RED, YELLOW, Color::Foreground, OWN]);
    let thick = PenStyle {
        width: Some(0.7),
        ..printed([0; 3])
    };
    let table = table(&[(1, thick), (7, printed([0, 0, 255]))]);
    let expected = [
        ([0; 3], 0.7),
        ([255, 255, 0], 0.25),
        ([0, 0, 255], 0.25),
        ([200, 30, 31], 0.25),
    ];
    assert_eq!(plotted(&doc, &table), expected);
    let sheet = plot_sheet_with(&doc, layout, Some(&table)).unwrap();
    // The layout's own lines are painted after those in its viewport.
    let own: Vec<_> = (sheet.paths.iter().rev().take(4).rev())
        .map(|p| (p.rgb, p.width))
        .collect();
    assert_eq!(own, expected);
}

#[test]
fn screening_thins_the_ink_and_grey_comes_before_it() {
    let (doc, _) = drawing(&[RED, YELLOW, Color::Foreground]);
    let half = PenStyle {
        screen: 50,
        ..PenStyle::OBJECT
    };
    let none = PenStyle {
        screen: 0,
        ..PenStyle::OBJECT
    };
    let grey_half = PenStyle { gray: true, ..half };
    let table = table(&[(1, half), (2, none), (7, grey_half)]);
    let colours: Vec<_> = plotted(&doc, &table).iter().map(|p| p.0).collect();
    assert_eq!(colours, [[255, 128, 128], [255; 3], [128; 3]]);
}

#[test]
fn numbers_of_one_shade_take_the_lower_ones_pen() {
    for (low, high) in [(1, 10), (2, 50), (3, 90), (4, 130), (5, 170), (6, 210)] {
        assert_eq!(aci_rgb(low), aci_rgb(high));
        let (r, g, b) = aci_rgb(high);
        let (doc, _) = drawing(&[Color::Rgb(r, g, b)]);
        let table = table(&[(low, printed([1; 3])), (high, printed([2; 3]))]);
        assert_eq!(plotted(&doc, &table)[0].0, [1; 3]);
    }
}

#[test]
fn a_pens_width_is_plotted_without_lineweights_and_scales_with_them() {
    let (mut doc, _) = drawing(&[RED, YELLOW]);
    let wide = PenStyle {
        width: Some(0.5),
        ..PenStyle::OBJECT
    };
    let table = table(&[(1, wide)]);
    let mut plot = doc.model_plot().clone();
    plot.flags &= !flags::PRINT_LINEWEIGHTS;
    doc.set_model_plot(plot.clone());
    let widths =
        |doc: &Document| -> Vec<f64> { plotted(doc, &table).iter().map(|p| p.1).collect() };
    assert_eq!(widths(&doc), [0.5, 0.0]);
    plot.scale = crate::PlotScale::Custom {
        paper_units: 2.0,
        drawing_units: 1.0,
    };
    plot.flags |= flags::PRINT_LINEWEIGHTS | flags::SCALE_LINEWEIGHTS;
    doc.set_model_plot(plot);
    assert_eq!(widths(&doc), [1.0, 0.5]);
}

#[test]
fn a_table_does_nothing_when_plot_styles_are_off() {
    let (mut doc, _) = drawing(&[RED]);
    let mut plot = doc.model_plot().clone();
    plot.flags &= !flags::PLOT_PLOT_STYLES;
    doc.set_model_plot(plot);
    let table = table(&[(1, printed([0; 3]))]);
    assert_eq!(plotted(&doc, &table), [([255, 0, 0], 0.25)]);
}

#[test]
fn black_behind_words_is_left_white_and_a_gradient_keeps_its_shades() {
    let settings = Document::default().model_plot().clone();
    let table = table(&[(1, printed([0; 3])), (2, printed([9; 3]))]);
    let pens = Pens::in_use(Some(&table), &settings).unwrap();
    assert_eq!(pens.backdrop([255, 0, 0]), [255; 3]);
    assert_eq!(pens.backdrop([255, 255, 0]), [9; 3]);
    assert_eq!(pens.backdrop([0; 3]), [0; 3]);
    let mut sheet = plot_sheet_with(&drawing(&[RED]).0, PlotSpace::Model, None).unwrap();
    for role in [FillRole::Ink, FillRole::Shade] {
        sheet.push_text_fill(vec![vec![Point::new(0.0, 0.0)]], [255, 0, 0], role);
    }
    let sheet = crate::plot::styles::coloured(sheet, &settings, Some(&pens));
    let fills: Vec<_> = sheet.fills.iter().map(|f| f.rgb).collect();
    assert_eq!(fills, [[0; 3], [255, 0, 0]]);
}

#[test]
fn an_unchanged_copy_of_a_built_in_table_is_that_table() {
    let all = |style| PenTable::new(vec![style; 255], false);
    let grey = PenStyle {
        gray: true,
        ..PenStyle::OBJECT
    };
    for (table, built_in) in [
        (all(PenStyle::OBJECT), Some(StyleTable::Acad)),
        (all(printed([0; 3])), Some(StyleTable::Monochrome)),
        (all(grey), Some(StyleTable::Grayscale)),
        (table(&[(200, printed([0; 3]))]), None),
        (PenTable::new(vec![PenStyle::OBJECT; 255], true), None),
    ] {
        assert_eq!(table.same_as_built_in(), built_in);
    }
}
