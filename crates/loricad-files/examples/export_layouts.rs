#![allow(clippy::print_stdout, clippy::unwrap_used)]
//! Writes a DXF (R2000) of a drawing with layouts, viewports and sheet
//! objects, for checking it with other programs (see
//! `tests/fixtures/check_layouts.py`).
//!
//!     cargo run -p loricad-files --example export_layouts -- out.dxf

use loricad_core::{
    Attr, Attributes, Color, Document, Entity, Layer, LayerId, Layout, Lineweight, Point, Viewport,
};

fn main() {
    let out = std::env::args().nth(1).expect("output file");
    let p = Point::new;
    let mut doc = Document::default();
    let walls = doc.allocate_layer_id();
    doc.push_layer(Layer {
        color: Color::Rgb(200, 40, 40),
        lineweight: Lineweight(50),
        ..Layer::new(walls, "Walls")
    });
    doc.add(Entity::Line {
        start: p(0.0, 0.0),
        end: p(12000.0, 6000.0),
    });
    doc.add_with(
        Entity::Circle {
            center: p(6000.0, 3000.0),
            radius: 2000.0,
        },
        Attributes::on_layer(walls),
    );
    doc.add(Entity::Arc {
        center: p(2000.0, 2000.0),
        radius: 1500.0,
        start: 0.3,
        end: 4.0,
    });
    doc.add(Entity::Rectangle {
        min: p(100.0, 100.0),
        max: p(900.0, 500.0),
    });
    doc.add_with(
        Entity::Polyline {
            points: vec![p(0.0, 0.0), p(500.0, 0.0), p(500.0, 500.0)],
            closed: false,
            bulges: vec![0.5, 0.0, 0.0],
            widths: vec![(10.0, 10.0), (0.0, 0.0), (0.0, 0.0)],
        },
        Attributes {
            layer: LayerId::DEFAULT,
            color: Attr::Set(Color::Rgb(10, 120, 200)),
            linetype: Attr::Set(loricad_core::LinetypeId::DASHED),
            lineweight: Attr::Set(Lineweight(70)),
            ..Attributes::on_layer(LayerId::DEFAULT)
        },
    );

    let (a3, mut first) = doc.new_layout("Plan", 420.0, 297.0);
    first.scale = 0.02;
    first.locked = true;
    first.set_frozen(&[walls], true);
    let second = Viewport {
        center: p(380.0, 40.0),
        width: 60.0,
        height: 50.0,
        view_center: p(500.0, 300.0),
        scale: 0.1,
        locked: false,
        on: false,
        frozen: Vec::new(),
        ccs: loricad_core::Ccs::WORLD,
        twist: 0.0,
        clip: None,
    };
    let a3_id = a3.id;
    let custom = Layout {
        id: loricad_core::LayoutId(a3_id.0 + 1),
        name: "Detail".into(),
        width: 200.0,
        height: 150.0,
        plot: loricad_core::PlotSettings::for_layout(200.0, 150.0),
        paper_frozen: Vec::new(),
    };
    let custom_id = custom.id;
    doc.set_layouts(vec![a3, custom]);
    doc.push_viewport(a3_id, first);
    doc.push_viewport(a3_id, second);
    doc.push_viewport(
        custom_id,
        Viewport::framing(p(100.0, 75.0), 180.0, 130.0, None),
    );
    doc.set_active_layout(Some(a3_id));
    doc.add(Entity::Rectangle {
        min: p(5.0, 5.0),
        max: p(415.0, 292.0),
    });
    doc.add(Entity::Line {
        start: p(5.0, 20.0),
        end: p(415.0, 20.0),
    });
    doc.set_active_layout(Some(custom_id));
    doc.add(Entity::Circle {
        center: p(100.0, 75.0),
        radius: 30.0,
    });
    doc.set_active_layout(None);
    let notes = loricad_files::save(std::path::Path::new(&out), &doc).unwrap();
    println!("notes: {notes:?}");
}
