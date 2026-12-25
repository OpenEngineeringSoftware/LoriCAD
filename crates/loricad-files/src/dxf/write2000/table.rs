//! ACAD_TABLE entities, in the layout AutoCAD 2018 writes
//! (`private_material/TableRef1.dxf`): the block reference part, then the
//! table's own part with its style and block record, the size of each row and
//! column, and one record per cell. The table is drawn by an anonymous block
//! (`*T1`...) holding its picture, with the first corner at the block's
//! origin. Not yet reopened in AutoCAD itself.
//!
//! Kept: the shape, the cells' text, merges and alignments, the style by
//! name. The table style carries its fills and borders (`table_style.rs`),
//! and the block draws them as solid hatches and coloured, weighted lines.
//! Not written: the cell values' type (all are text), rotated text and
//! number formats, which the model has none of. A cell's
//! alignment is always written, so the table reopens as it was drawn here
//! (AutoCAD's own cells without one are centred). Proxy graphics (groups 160
//! and 310) are left out; AutoCAD makes its own. The group 93 to 96 values
//! are those of AutoCAD's own tables, which say none of the rows is a
//! suppressed title or header.

use loricad_core::hatch::{
    HatchBoundary, HatchEntity, HatchFill, HatchLoop, HatchLoopFlags, HatchPolyline,
};
use loricad_core::{
    table_style_key, Attr, Color, Document, Entity, EntityId, Object, Point, Table,
};

use super::blocks::NO_OBJECT;
use super::text::escaped;
use super::{hex, Ids};
use crate::dxf::write::{finite, Out};
use crate::FileError;

/// How many tables the drawing has among its objects.
pub(super) fn count(document: &Document) -> usize {
    document
        .objects()
        .iter()
        .filter(|o| matches!(o.entity, Entity::Table(_)))
        .count()
}

/// The `*T` names of the drawing's tables, in object order.
pub(super) fn block_names(document: &Document) -> Vec<(EntityId, String)> {
    document
        .objects()
        .iter()
        .filter(|o| matches!(o.entity, Entity::Table(_)))
        .enumerate()
        .map(|(i, o)| (o.id, format!("*T{}", i + 1)))
        .collect()
}

/// What a table's block holds: its picture with the first corner at the
/// origin and the columns along x (the entity places and turns it).
pub(super) fn block_pieces(object: &Object, table: &Table) -> Vec<Object> {
    let local = Table {
        origin: Point::new(0.0, 0.0),
        rotation: 0.0,
        ..table.clone()
    };
    let own = |entity: Entity| Object::new(NO_OBJECT, entity, object.attrs.clone(), None);
    let mut pieces = Vec::new();
    // As AutoCAD draws them: each filled cell as a solid hatch, then the
    // lines, each border with its own colour and lineweight.
    for (corners, colour) in local.fill_quads() {
        let ring = HatchPolyline {
            vertices: corners.to_vec(),
            bulges: Vec::new(),
            closed: true,
        };
        let loop_ = HatchLoop {
            flags: HatchLoopFlags(HatchLoopFlags::EXTERNAL | HatchLoopFlags::POLYLINE),
            boundary: HatchBoundary::Polyline(ring),
            sources: Vec::new(),
        };
        let mut piece = own(Entity::Hatch(Box::new(HatchEntity::new(
            vec![loop_],
            HatchFill::Solid,
        ))));
        if let Color::Rgb(..) = colour {
            piece.attrs.color = Attr::Set(colour);
        }
        pieces.push(piece);
    }
    for stroke in local.border_strokes() {
        let mut piece = own(Entity::Line {
            start: stroke.start,
            end: stroke.end,
        });
        if let Some(colour @ Color::Rgb(..)) = stroke.colour {
            piece.attrs.color = Attr::Set(colour);
        }
        if let Some(weight) = stroke.weight {
            piece.attrs.lineweight = Attr::Set(weight);
        }
        pieces.push(piece);
    }
    pieces.extend(local.plain_picture().into_iter().map(own));
    pieces
}

/// What follows the entity header: the whole of the table's own data.
pub(super) fn entity(
    out: &mut Out,
    ids: &Ids,
    document: &Document,
    object: &Object,
    t: &Table,
) -> Result<(), FileError> {
    let Some((block, record)) = ids.table_blocks.get(&object.id) else {
        return Err(FileError::Invalid("a table has no block".into()));
    };
    let style = document
        .table_styles()
        .iter()
        .position(|s| table_style_key(&s.name) == table_style_key(&t.style))
        .and_then(|i| ids.table_styles.get(i))
        .or(ids.table_styles.first())
        .copied()
        .unwrap_or_default();
    let (sin, cos) = t.rotation.sin_cos();
    out.pair(100, "AcDbBlockReference");
    out.pair(2, block);
    out.point3(10, finite(t.origin.x)?, finite(t.origin.y)?, 0.0);
    out.pair(100, "AcDbTable");
    out.pair(280, 0);
    out.pair(342, hex(style));
    out.pair(343, hex(*record));
    out.point3(11, finite(cos)?, finite(sin)?, 0.0);
    out.pair(90, 22);
    out.pair(91, t.rows.len());
    out.pair(92, t.columns.len());
    for code in [93, 94, 95, 96] {
        out.pair(code, 0);
    }
    for height in &t.rows {
        out.pair(141, finite(*height)?);
    }
    for width in &t.columns {
        out.pair(142, finite(*width)?);
    }
    let columns = t.columns.len();
    for (at, text) in t.cells.iter().enumerate() {
        let (row, column) = (at / columns, at % columns);
        let block = t.merges.iter().find(|m| m.contains(row, column));
        let covered = block.is_some_and(|m| (m.row, m.column) != (row, column));
        let span = block
            .filter(|_| !covered)
            .map_or((1, 1), |m| (m.columns, m.rows));
        cell(out, covered, span, t.align_of(row, column).code(), text);
    }
    Ok(())
}

/// One cell record: the span of its merged block (on the top left cell), 1
/// on a cell a block covers, its alignment, and its text.
fn cell(out: &mut Out, covered: bool, (across, down): (usize, usize), align: u8, text: &str) {
    let has_text = !covered && !text.is_empty();
    out.pair(171, 1);
    out.pair(172, 0);
    out.pair(173, i32::from(covered));
    out.pair(174, 0);
    out.pair(175, across);
    out.pair(176, down);
    // The flags: bit 0 says the alignment is the cell's own, 262144 that the
    // value is text.
    let flags = if covered { 0 } else { 1 } | if has_text { 262_144 } else { 0 };
    out.pair(91, flags);
    out.pair(178, 0);
    out.pair(145, 0.0);
    if !covered {
        out.pair(170, align);
    }
    out.pair(92, 0);
    out.pair(301, "CELL_VALUE");
    out.pair(93, if has_text { 6 } else { 7 });
    out.pair(90, if has_text { 4 } else { 0 });
    if has_text {
        out.pair(1, escaped(text));
    }
    out.pair(94, 0);
    out.pair(300, "");
    out.pair(
        302,
        if has_text {
            escaped(text)
        } else {
            String::new()
        },
    );
    out.pair(304, "ACVALUE_END");
}

#[cfg(test)]
mod tests {
    use loricad_core::{CellAlign, Document, Entity, Point, Table, TextStyleId};

    use crate::dxf::{read, write2000};

    /// A rotated 3 by 3 table with a title merged across the top row, text
    /// in some cells and four alignments.
    fn table() -> Table {
        let mut t = Table::new(
            Point::new(40.0, 120.0),
            3,
            3,
            8.0,
            30.0,
            2.5,
            TextStyleId::STANDARD,
        );
        t.rotation = 0.5;
        t.rows[1] = 12.0;
        t.columns[2] = 45.0;
        t.cells[0] = "Parts".to_owned();
        t.cells[3] = "Door".to_owned();
        t.cells[5] = "Oak".to_owned();
        t.cells[7] = "Ø 5 – deep".to_owned();
        let t = t.with_merged((0, 0), (0, 2)).unwrap();
        let t = t.with_align(0, 0, CellAlign::MiddleCenter).unwrap();
        let t = t.with_align(1, 0, CellAlign::TopLeft).unwrap();
        let t = t.with_align(1, 2, CellAlign::BottomRight).unwrap();
        t.with_align(2, 1, CellAlign::MiddleCenter).unwrap()
    }

    fn read_back(document: &Document) -> Document {
        let bytes = write2000::write(document).unwrap().bytes;
        read::read(&bytes).unwrap().document
    }

    #[test]
    fn a_table_comes_back_with_its_shape_text_merges_and_alignments() {
        let mut document = Document::default();
        document.add(Entity::Table(Box::new(table())));
        let back = read_back(&document);
        let Entity::Table(t) = &back.objects()[0].entity else {
            panic!("a table");
        };
        let want = table();
        assert_eq!((t.rows.len(), t.columns.len()), (3, 3));
        assert_eq!(t.rows, want.rows);
        assert_eq!(t.columns, want.columns);
        assert_eq!(t.merges, want.merges);
        // Every cell's alignment is written, the default included, but not a
        // covered cell's (the merged block's top left cell speaks for it).
        for at in (0..9).filter(|at| ![1, 2].contains(at)) {
            let (row, column) = (at / 3, at % 3);
            assert_eq!(t.align_of(row, column), want.align_of(row, column), "{at}");
        }
        assert_eq!(t.cells, want.cells);
        assert_eq!(t.origin, want.origin);
        assert!((t.rotation - want.rotation).abs() < 1e-9);
    }

    #[test]
    fn the_table_is_an_entity_with_a_block_and_a_style() {
        let mut document = Document::default();
        document.add(Entity::Table(Box::new(table())));
        let encoded = write2000::write(&document).unwrap();
        let text = String::from_utf8_lossy(&encoded.bytes);
        for needle in [
            "ACAD_TABLE",
            "AcDbTable",
            "*T1",
            "ACAD_TABLESTYLE",
            "TABLESTYLE",
            "AcDbTableStyle",
            "CELL_VALUE",
        ] {
            assert!(text.contains(needle), "{needle} is written");
        }
        // The picture is the block's: lines and text, none in model space.
        let blocks = text.split("BLOCKS").nth(1).unwrap_or_default();
        assert!(blocks.contains("LINE") && blocks.contains("MTEXT"));
    }

    #[test]
    fn a_style_with_fills_and_borders_comes_back_with_them_and_the_block_draws_them() {
        use loricad_core::{border, Color, Lineweight, RowKind, TableStyle};
        let mut style = TableStyle {
            name: "Plan".into(),
            header_suppressed: true,
            ..TableStyle::standard()
        };
        style.cells[RowKind::Data.index()].fill = Some(Color::Rgb(0, 0, 255));
        style.cells[RowKind::Title.index()].fill = Some(Color::Rgb(255, 0, 0));
        let heavy = &mut style.cells[RowKind::Data.index()].borders[border::TOP];
        heavy.weight = Some(Lineweight(70));
        heavy.colour = Some(Color::Rgb(255, 0, 0));
        style.cells[RowKind::Data.index()].borders[border::INSIDE_V].visible = false;
        let mut document = Document::default();
        document.set_table_styles(vec![TableStyle::standard(), style.clone()], "Plan");
        let drawn = style.applied_to(&table());
        document.add(Entity::Table(Box::new(drawn.clone())));
        let encoded = write2000::write(&document).unwrap();
        let text = String::from_utf8_lossy(&encoded.bytes);
        let blocks = text.split("BLOCKS").nth(1).unwrap_or_default();
        assert!(blocks.contains("HATCH"), "the fills are solid hatches");
        let back = read_back(&document);
        let got = back.table_style("Plan").expect("the style is written");
        assert_eq!(got.cells, style.cells);
        assert!(got.header_suppressed && !got.title_suppressed);
        let Entity::Table(t) = &back.objects()[0].entity else {
            panic!("a table");
        };
        assert_eq!(t.style, "Plan");
        assert_eq!(t.fills, drawn.fills);
        assert_eq!(t.borders, drawn.borders);
    }

    #[test]
    fn two_tables_have_two_blocks_and_a_drawing_with_none_has_no_table_objects() {
        let mut document = Document::default();
        document.add(Entity::Table(Box::new(table())));
        document.add(Entity::Table(Box::new(table())));
        let text = String::from_utf8_lossy(&write2000::write(&document).unwrap().bytes).to_string();
        assert!(text.contains("*T1") && text.contains("*T2"));
        let empty = String::from_utf8_lossy(&write2000::write(&Document::default()).unwrap().bytes)
            .to_string();
        assert!(!empty.contains("TABLESTYLE") && !empty.contains("ACAD_TABLE"));
    }
}
