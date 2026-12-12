//! A kind of definition in the Content Manager, other than blocks (issue
//! #324), written once for every kind: its own part of the tree (My ... with
//! its folders, This drawing, Built-in, Favourites, Recent, Trash), its pictures or list in
//! the contents pane, its details, and the import of its file. A kind says
//! what is particular to it through [`ShelfKind`]; linetypes are one
//! (`linetypes.rs`). Hatch patterns have their own copy (`patterns/`) until
//! they move onto this one.
//!
//! The library keeps the definitions (`loricad_content::library::Stored`);
//! this module only shows them and turns clicks into changes of the library,
//! or into a request to the app for what concerns the drawing.

use eframe::egui;
use loricad_content::blocks_payload::folder;
use loricad_content::library::{fold, Library, Shelved, Stored};
use loricad_core::Document;
use loricad_ui::i18n::tr;

use super::actions::Action;
use super::{Env, Place, Request, Window};

mod details;
mod drawing;
pub(super) mod import;
mod import_window;
mod pane;
mod run;
pub(super) mod tree;
mod words;

pub use drawing::Drawn;
#[cfg(test)]
pub use drawing::{items as drawing_items, Kin};
pub use import::Draft;
pub use run::ShelfAction;
pub use words::{fill, Words};

/// What a kind of definition has of its own.
pub trait ShelfKind: 'static {
    type Def: Stored + std::fmt::Debug + PartialEq;
    /// The words that name the kind (English keys).
    const WORDS: Words;
    /// The import window offers to draw at real size.
    const REAL_SIZE: bool;

    /// The app's own definitions, in the order they are shown.
    fn built_in() -> Vec<Self::Def>;
    /// The definitions of a file's text.
    fn read_file(text: &str) -> Vec<Self::Def>;
    /// Whether the definition's lengths are millimetres.
    fn metric(def: &Self::Def) -> bool;
    /// A picture of `def` in `rect`; at its real size when `true_size`.
    fn paint(
        painter: &egui::Painter,
        rect: egui::Rect,
        def: &Self::Def,
        color: egui::Color32,
        true_size: bool,
    );
    /// A few words on `def` beside its name in the details (translated).
    fn facts(def: &Self::Def) -> String;
    fn wrap(place: ShelfPlace) -> Place;
    fn unwrap(place: &Place) -> Option<&ShelfPlace>;
    fn act(action: ShelfAction) -> Action;
    fn state(window: &mut Window) -> &mut ShelfState<Self::Def>;
    fn state_ref(window: &Window) -> &ShelfState<Self::Def>;
    /// What a double-click asks the app to do with the definition `name`.
    /// the flag says the user agreed to replace the drawing's own.
    fn use_it(name: String, replace: bool) -> Request;
    /// Ask the app for a file to import.
    fn pick_file() -> Request;
    /// The open drawing's own definitions, by name, each with a line on
    /// what uses it (translated).
    fn of_drawing(doc: &Document) -> Vec<(Self::Def, String)>;
    /// Whether two definitions draw the same, whatever their units.
    fn same(a: &Self::Def, b: &Self::Def) -> bool;
    /// Why the library cannot keep `def`, if it cannot (translated).
    fn not_storable(def: &Self::Def) -> Option<String>;
}

/// Where in a kind's part of the tree the window is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShelfPlace {
    /// My ..., in this folder (`""` for the top).
    Mine(String),
    /// The open drawing's own.
    Drawing,
    BuiltIn,
    Favourites,
    /// The ones last used.
    Recent,
    Trash,
}

impl ShelfPlace {
    /// The heading of the contents pane.
    fn title(&self, words: &Words) -> String {
        match self {
            Self::Mine(path) if path.is_empty() => tr(words.mine).into_owned(),
            Self::Mine(path) => format!("{} / {}", tr(words.mine), path.replace('/', " / ")),
            Self::Drawing => tr(words.drawing).into_owned(),
            Self::BuiltIn => tr(words.built_in).into_owned(),
            Self::Favourites => tr(words.favourites).into_owned(),
            Self::Recent => tr(words.recent).into_owned(),
            Self::Trash => tr(words.trash).into_owned(),
        }
    }

    /// What the contents pane says when the place is empty (an English key).
    fn empty_text(&self, words: &Words) -> &'static str {
        match self {
            Self::Favourites => words.empty_favourites,
            Self::Recent => words.empty_recent,
            Self::Drawing => words.empty_drawing,
            Self::Trash => loricad_ui::key!("The Trash is empty."),
            _ => words.empty_mine,
        }
    }
}

/// A definition the user picked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Chosen {
    Library(i64),
    /// A built-in one, by name.
    BuiltIn(String),
    Trashed(i64),
    /// One of the open drawing's, by name.
    Drawing(String),
}

/// A name being typed.
#[derive(Clone, Debug)]
pub enum ShelfEditing {
    NewFolder { parent: String, text: String },
    RenameFolder { path: String, text: String },
    Rename { id: i64, text: String },
}

/// What the window keeps of a kind between frames.
pub struct ShelfState<D> {
    pub chosen: Option<Chosen>,
    pub editing: Option<ShelfEditing>,
    pub import: Option<Draft<D>>,
    /// The description being typed, and the definition it is for.
    pub description: Option<(i64, String)>,
    /// The import window draws every definition at its real size.
    pub true_size: bool,
    /// A definition the drawing has under the same name but another
    /// pattern, waiting for the user to say whether to replace it.
    pub offer: Option<String>,
    /// Definitions of the drawing to add whose name is taken (built in when
    /// `true`), waiting for the user's answer.
    pub waiting: Vec<(String, bool)>,
}

impl<D> Default for ShelfState<D> {
    fn default() -> Self {
        Self {
            chosen: None,
            editing: None,
            import: None,
            description: None,
            true_size: false,
            offer: None,
            waiting: Vec::new(),
        }
    }
}

/// One definition to show.
#[derive(Clone, Debug)]
pub struct Item<D> {
    pub chosen: Chosen,
    pub def: D,
    pub favourite: bool,
    /// One of the drawing's: what uses it and how it stands against the
    /// library and the built-in ones.
    pub drawn: Option<Drawn>,
}

/// What a kind's part of the window shows in one frame.
pub struct ShelfSnap<D> {
    pub problem: Option<String>,
    pub folders: Vec<String>,
    /// The folders directly in the place shown (My ... only).
    pub subfolders: Vec<String>,
    pub items: Vec<Item<D>>,
    pub chosen: Option<Item<D>>,
    pub favourites: usize,
    pub trash: usize,
}

impl<D> Default for ShelfSnap<D> {
    fn default() -> Self {
        Self {
            problem: None,
            folders: Vec::new(),
            subfolders: Vec::new(),
            items: Vec::new(),
            chosen: None,
            favourites: 0,
            trash: 0,
        }
    }
}

fn library_item<D: Stored>(p: &Shelved<D>, lib: &Library) -> Item<D> {
    let chosen = if p.deleted == 0 {
        Chosen::Library(p.id)
    } else {
        Chosen::Trashed(p.id)
    };
    Item {
        chosen,
        def: p.definition.clone(),
        favourite: p.deleted == 0 && lib.is_favourite::<D>(p.name()),
        drawn: None,
    }
}

fn built_in_item<D: Stored>(def: &D, lib: Option<&Library>) -> Item<D> {
    Item {
        chosen: Chosen::BuiltIn(def.name().to_owned()),
        def: def.clone(),
        favourite: lib.is_some_and(|l| l.is_favourite::<D>(def.name())),
        drawn: None,
    }
}

/// The built-in definition `name` (any case).
fn find_built_in<K: ShelfKind>(name: &str) -> Option<K::Def> {
    K::built_in()
        .into_iter()
        .find(|d| d.name().eq_ignore_ascii_case(name))
}

/// The built-in or live library definition `name` (any case), as a list of
/// names (favourites, recents) holds it.
fn named_item<K: ShelfKind>(name: &str, lib: &Library) -> Option<Item<K::Def>> {
    match find_built_in::<K>(name) {
        Some(def) => Some(built_in_item(&def, Some(lib))),
        None => lib
            .live::<K::Def>()
            .iter()
            .find(|p| p.name().eq_ignore_ascii_case(name))
            .map(|p| library_item(p, lib)),
    }
}

/// Whether the name or description of `def` has every one of the search's
/// words.
fn matches<D: Stored>(def: &D, words: &[String]) -> bool {
    let text = fold(&format!("{} {}", def.name(), def.description()));
    words.iter().all(|w| text.contains(w.as_str()))
}

/// What a kind's part of the window shows of `place` with `search`.
pub fn take<K: ShelfKind>(
    place: &ShelfPlace,
    state: &ShelfState<K::Def>,
    search: &str,
    env: &Env,
) -> ShelfSnap<K::Def> {
    let words: Vec<String> = fold(search).split_whitespace().map(str::to_owned).collect();
    let read = env.library.with(|lib| {
        let mut snap = ShelfSnap {
            folders: lib.folders_of::<K::Def>(),
            favourites: lib.favourites_of::<K::Def>().len(),
            trash: lib.trash_of::<K::Def>().len(),
            ..ShelfSnap::default()
        };
        let named = |names: &[String]| -> Vec<Item<K::Def>> {
            names
                .iter()
                .filter_map(|n| named_item::<K>(n, lib))
                .collect()
        };
        snap.items = match place {
            ShelfPlace::Mine(path) => {
                snap.subfolders = snap
                    .folders
                    .iter()
                    .filter(|f| folder::same(folder::parent(f), path))
                    .cloned()
                    .collect();
                let here = lib.shelved_in::<K::Def>(path);
                here.iter().map(|p| library_item(p, lib)).collect()
            }
            ShelfPlace::Drawing => drawing::items::<K>(env.document, Some(lib)),
            ShelfPlace::BuiltIn => K::built_in()
                .iter()
                .map(|d| built_in_item(d, Some(lib)))
                .collect(),
            ShelfPlace::Favourites => named(lib.favourites_of::<K::Def>()),
            ShelfPlace::Recent => named(lib.recents_of::<K::Def>()),
            ShelfPlace::Trash => lib
                .trash_of::<K::Def>()
                .iter()
                .map(|p| library_item(p, lib))
                .collect(),
        };
        snap.chosen = match &state.chosen {
            Some(Chosen::Library(id) | Chosen::Trashed(id)) => {
                lib.shelved::<K::Def>(*id).map(|p| library_item(&p, lib))
            }
            Some(Chosen::BuiltIn(name)) => {
                find_built_in::<K>(name).map(|d| built_in_item(&d, Some(lib)))
            }
            Some(Chosen::Drawing(name)) => drawing::item::<K>(env.document, Some(lib), name),
            None => None,
        };
        snap
    });
    let mut snap = read.unwrap_or_else(|error| {
        // Without a library the built-in definitions can still be shown.
        let mut snap = ShelfSnap {
            problem: Some(error.to_string()),
            ..ShelfSnap::default()
        };
        if *place == ShelfPlace::BuiltIn {
            snap.items = K::built_in()
                .iter()
                .map(|d| built_in_item(d, None))
                .collect();
        }
        if *place == ShelfPlace::Drawing {
            snap.items = drawing::items::<K>(env.document, None);
        }
        snap.chosen = match &state.chosen {
            Some(Chosen::BuiltIn(name)) => {
                find_built_in::<K>(name).map(|d| built_in_item(&d, None))
            }
            Some(Chosen::Drawing(name)) => drawing::item::<K>(env.document, None, name),
            _ => None,
        };
        snap
    });
    snap.items.retain(|i| matches(&i.def, &words));
    snap
}
