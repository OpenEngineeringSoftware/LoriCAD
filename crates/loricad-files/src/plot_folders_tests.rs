use super::*;

const OFFICE: &[u8] = include_bytes!("../tests/fixtures/office.ctb");

/// Two folders of their own, removed when the test ends.
struct Folders(PathBuf, PlotFolders);

impl Folders {
    fn new(test: &str) -> Self {
        let root = std::env::temp_dir().join(format!("loricad-ctb-{test}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let (drawing, styles) = (root.join("drawing"), root.join("styles"));
        for folder in [&drawing, &styles] {
            fs::create_dir_all(folder).unwrap();
        }
        let folders = PlotFolders {
            drawing: Some(drawing),
            styles: Some(styles),
        };
        Self(root, folders)
    }

    fn write(&self, folder: &str, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.0.join(folder).join(name);
        fs::write(&path, bytes).unwrap();
        path
    }
}

impl Drop for Folders {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_table_beside_the_drawing_comes_before_loricads_own() {
    let folders = Folders::new("order");
    let own = folders.write("styles", "Bureau.ctb", OFFICE);
    let found = |name| match folders.1.table(name) {
        NamedTable::File { path, .. } => Some(path),
        _ => None,
    };
    assert_eq!(found("bureau.CTB"), Some(own));
    let beside = folders.write("drawing", "bureau.ctb", OFFICE);
    assert_eq!(found("Bureau.ctb"), Some(beside));
    folders.write("styles", "Autre.ctb", OFFICE);
    folders.write("styles", "notes.txt", b"");
    let names: Vec<_> = folders.1.table_files().into_iter().map(|f| f.0).collect();
    assert_eq!(names, ["bureau.ctb", "Autre.ctb"]);
}

#[test]
fn a_built_in_table_gives_way_only_to_a_changed_file() {
    let folders = Folders::new("built-in");
    let built_in = NamedTable::BuiltIn(StyleTable::Monochrome);
    assert_eq!(folders.1.table("Monochrome.ctb"), built_in);
    folders.write("styles", "monochrome.ctb", b"damaged");
    assert_eq!(folders.1.table("monochrome.ctb"), built_in);
    folders.write("styles", "monochrome.ctb", OFFICE);
    let table = folders.1.table("monochrome.ctb");
    assert!(matches!(table, NamedTable::File { .. }), "{table:?}");
}

#[test]
fn a_table_that_cannot_be_used_says_which_way() {
    let folders = Folders::new("why");
    folders.write("styles", "text.ctb", b"not a table");
    folders.write("styles", "cut.ctb", &OFFICE[..200]);
    folders.write("styles", "big.ctb", &vec![0; MAX_FILE as usize + 1]);
    let why = |name| match folders.1.table(name) {
        NamedTable::Unreadable { why, .. } => Some(why),
        _ => None,
    };
    assert_eq!(why("text.ctb"), Some(TableError::NotATable));
    assert_eq!(why("big.ctb"), Some(TableError::NotATable));
    assert_eq!(why("cut.ctb"), Some(TableError::Damaged));
    assert_eq!(folders.1.table("other.ctb"), NamedTable::Missing);
    assert_eq!(folders.1.table("office.stb"), NamedTable::ByName);
    let none = NamedTable::BuiltIn(StyleTable::None);
    assert_eq!(folders.1.table("  "), none);
}

#[test]
fn a_name_from_a_drawing_never_leads_out_of_the_folders() {
    let folders = Folders::new("escape");
    let outside = folders.0.join("outside.ctb");
    fs::write(&outside, OFFICE).unwrap();
    for name in [
        "../outside.ctb",
        "..\\outside.ctb",
        &outside.to_string_lossy(),
    ] {
        assert_eq!(folders.1.table(name), NamedTable::Missing, "{name}");
    }
}

#[test]
fn a_plot_written_to_a_file_uses_the_table() {
    use loricad_core::{Attr, Attributes, Color, Entity, LayerId, Point};
    let folders = Folders::new("plot");
    folders.write("drawing", "office.ctb", OFFICE);
    let mut doc = Document::default();
    let mut attrs = Attributes::on_layer(LayerId::DEFAULT);
    attrs.color = Attr::Set(Color::Rgb(255, 255, 0));
    let (start, end) = (Point::new(0.0, 0.0), Point::new(10.0, 5.0));
    doc.add_with(Entity::Line { start, end }, attrs);
    let mut plot = doc.model_plot().clone();
    plot.style_sheet = "Office.ctb".into();
    doc.set_model_plot(plot);
    let path = folders.0.join("out.svg");
    let never = std::sync::atomic::AtomicBool::new(false);
    for (from, colour) in [
        (&folders.1, "#0000ff"),
        (&PlotFolders::default(), "#ffff00"),
    ] {
        crate::plot_cancellable(&path, &doc, PlotSpace::Model, from, &never).unwrap();
        let svg = fs::read_to_string(&path).unwrap();
        assert!(svg.contains(colour), "{colour}");
    }
}
