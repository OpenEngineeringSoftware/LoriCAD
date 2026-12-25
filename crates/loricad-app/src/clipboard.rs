//! Cut, Copy, Copy with Base Point, Paste, Paste as Block and Paste to
//! Original Coordinates.
//!
//! What is copied is a small drawing (`Document::extract`): the objects and
//! the tables they might need. Pasting brings it into the active drawing with
//! `Document::absorb`, which matches layers, styles, linetypes and blocks by
//! name and adds the ones that are missing. The system clipboard also
//! offers a vector representation to other applications.

use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use loricad_commands::{Cancelled, Command, Editor, RemoveEntities};
use loricad_core::{Document, Entity, EntityId, Point};
use loricad_files::{FileFormat, Loaded, NativeFormat};

use crate::state::AppState;
use crate::xref_cmd::host_dir;
use loricad_commands::Wording;
use loricad_ui::key;

/// The first word of the text put on the system clipboard.
const MARK: &str = "loricad-clipboard";

#[cfg(all(windows, not(test)))]
mod autocad;
#[cfg(windows)]
mod autocad_record;
mod external;
mod images;
pub(crate) use images::pictures_to_back;
mod keys;
mod origin;
pub use keys::shortcut;
mod paste;
use paste::{paste, Paste};
mod publish;
mod viewports;

/// Why `ids` cannot be copied out of `document`, or `None` when they can.
/// Copying an external reference would carry its snapshot without the record
/// that makes it a reference, so it is refused rather than flattened.
fn refusal(document: &Document, ids: &[EntityId]) -> Option<&'static str> {
    document.xref_reachable_from(ids).map(|_| {
        key!("An external reference cannot be copied to another drawing yet; attach it in the target drawing.")
    })
}

/// What Copy and Cut last put aside.
#[derive(Clone)]
pub struct Clipboard {
    drawing: Document,
    /// The point that lands on the insertion point when pasting.
    base: Point,
    warnings: Vec<String>,
    /// The drawing it was copied from (`AppState::drawing_key`).
    from: Option<u64>,
}

impl Clipboard {
    /// The objects `ids` of `document`, a drawing in `folder`; with no `base`
    /// it is the lower left corner of what is copied. `None` when none of
    /// them exist.
    fn of(
        document: &Document,
        folder: Option<&str>,
        ids: &[EntityId],
        base: Option<Point>,
    ) -> Option<Clipboard> {
        let copied = document.extract_with_viewports(ids);
        let clip = Self::with_corner(copied, base, Vec::new())?;
        Some(clip.with_full_paths(folder.map(Path::new)))
    }

    /// What another program copied. The viewports of its file are those of
    /// its layouts, not something that was copied.
    fn from_import(imported: Loaded) -> Option<Self> {
        let drawing = match imported.document.xrefs().is_empty() {
            true => imported.document.without_viewports(),
            false => None,
        };
        let drawing = drawing.unwrap_or(imported.document);
        Self::with_corner(drawing, None, imported.warnings)
    }

    fn with_corner(drawing: Document, base: Option<Point>, warnings: Vec<String>) -> Option<Self> {
        let corner = drawing
            .objects()
            .iter()
            .filter_map(|o| {
                // A construction line or ray has no corner: its base point.
                let b = o.entity.bounds();
                match o.entity.infinite_line() {
                    Some((origin, ..)) => Some(origin),
                    None => b.is_finite().then_some(b.min),
                }
            })
            .reduce(|a, b| Point::new(a.x.min(b.x), a.y.min(b.y)))?;
        Some(Clipboard {
            drawing,
            base: base.unwrap_or(corner),
            warnings,
            from: None,
        })
    }

    /// How many objects the user copied: a clipped viewport and its outline
    /// are one.
    fn count(&self) -> usize {
        self.drawing.objects().len() - self.clipped_viewports()
    }

    /// The text for the system clipboard.
    fn to_text(&self) -> Option<String> {
        let encoded = NativeFormat.write(&self.drawing).ok()?;
        let json = String::from_utf8(encoded.bytes).ok()?;
        Some(format!(
            "{MARK} {:?} {:?}\n{json}",
            self.base.x, self.base.y
        ))
    }

    fn from_text(text: &str) -> Option<Clipboard> {
        let (head, json) = text.split_once(['\n', '\r'])?;
        let mut words = head.split(' ');
        if words.next()? != MARK {
            return None;
        }
        let base = Point::new(words.next()?.parse().ok()?, words.next()?.parse().ok()?);
        let drawing = NativeFormat.read(json.as_bytes()).ok()?.document;
        Some(Clipboard {
            drawing,
            base,
            warnings: Vec::new(),
            from: None,
        })
    }

    fn shifted(&self, to: Point) -> Vec<Entity> {
        let (dx, dy) = (to.x - self.base.x, to.y - self.base.y);
        self.drawing
            .objects()
            .iter()
            .map(|o| o.entity.translated(dx, dy))
            .collect()
    }
}

#[derive(Default)]
struct Inner {
    clipboard: Option<Clipboard>,
    /// The last native payload published to the system clipboard.
    written: String,
    /// What went wrong after a copy had ended, still to be said.
    late: Option<String>,
}

/// The clipboard, shared with the command thread that COPYBASE runs on.
#[derive(Clone, Default)]
pub struct ClipboardSlot(Arc<Mutex<Inner>>);

impl ClipboardSlot {
    fn inner(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What a paste would bring: a drawing copied in another window (or
    /// since this one copied), else the last thing copied here.
    fn current(&self) -> Option<PasteSource> {
        let seen = system::read_native().or_else(system::read);
        if let Some(text) = seen.as_ref() {
            let mut inner = self.inner();
            if *text == inner.written {
                return inner
                    .clipboard
                    .clone()
                    .map(Box::new)
                    .map(PasteSource::Native);
            }
            if let Some(foreign) = Clipboard::from_text(text) {
                inner.written.clone_from(text);
                inner.clipboard = Some(foreign);
                return inner
                    .clipboard
                    .clone()
                    .map(Box::new)
                    .map(PasteSource::Native);
            }
        }
        let typed = system::vectors();
        let fallback = || seen.as_deref().and_then(external::Payload::from_text);
        let payload = match typed {
            Some(external::Payload::Unavailable(_)) | None => fallback().or(typed),
            usable => usable,
        };
        if let Some(payload) = payload {
            return Some(PasteSource::External(payload));
        }
        self.inner()
            .clipboard
            .clone()
            .map(Box::new)
            .map(PasteSource::Native)
    }
}

mod system;

enum PasteSource {
    Native(Box<Clipboard>),
    External(external::Payload),
}

impl AppState {
    /// Copy `ids` of the active drawing to the clipboard. Returns whether
    /// anything was copied.
    pub(crate) fn copy_to_clipboard(&mut self, ids: &[EntityId], base: Option<Point>) -> bool {
        let folder = self.xref_host_dir();
        let document = self.docs[self.active].session.document();
        if let Some(why) = refusal(document, ids) {
            self.message = why.to_owned();
            return false;
        }
        let from = self.drawing_key();
        match Clipboard::of(document, folder.as_deref(), ids, base) {
            Some(clip) => {
                let clip = Clipboard { from, ..clip };
                let said = Wording::new(key!("Copied %{objects}"), &[]);
                self.set_message(said.part("objects", crate::text::objects(clip.count())));
                let wake = Arc::new(self.io.command_waker());
                if let Some(warning) = self.clipboard.set(clip, Some(wake)) {
                    self.tell(warning);
                }
                true
            }
            None => {
                self.message = key!("Nothing to copy").to_owned();
                false
            }
        }
    }

    /// Cut: copy the selection, then erase it.
    fn cut_to_clipboard(&mut self) {
        let ids: Vec<_> = self.selection().iter().copied().collect();
        let ids = self.session().document().with_whole_viewports(&ids);
        if !self.copy_to_clipboard(&ids, None) {
            return;
        }
        if !ids.is_empty() {
            self.perform(RemoveEntities::new(ids));
            self.message = key!("Cut to the clipboard").to_owned();
        }
    }

    fn paste_clipboard(&mut self, how: Paste) {
        let clip = match self.clipboard.current() {
            Some(PasteSource::Native(clip)) => *clip,
            Some(PasteSource::External(payload)) => {
                let units = self.session().document().units().insert;
                let folder = payload.folder();
                self.start_command("PASTECLIP", move |ed| match payload.load(units) {
                    Ok(imported) => {
                        if let Some(clip) = Clipboard::from_import(imported) {
                            paste(ed, clip.with_full_paths(folder.as_deref()), how, false)?;
                        } else {
                            ed.say(key!("The clipboard is empty"));
                        }
                        Ok(())
                    }
                    Err(error) => {
                        ed.say(crate::message_language::because(
                            key!("Unable to paste: %{why}"),
                            error.to_string(),
                        ));
                        Ok(())
                    }
                });
                return;
            }
            None => {
                self.message = key!("The clipboard is empty").to_owned();
                return;
            }
        };
        if !clip.drawing.xrefs().is_empty() {
            self.message = key!("An external reference cannot be copied to another drawing yet; attach it in the target drawing.").to_owned();
            return;
        }
        let own = clip.from.is_some() && clip.from == self.drawing_key();
        if how == Paste::Original {
            self.paste_in_place(clip, own);
        } else {
            self.start_command("PASTECLIP", move |ed| paste(ed, clip, how, own));
        }
    }
}

/// COPYCLIP and COPYBASE share clipboard publication on the command thread.
fn copy_picked(
    ed: &mut Editor,
    slot: ClipboardSlot,
    from: Option<u64>,
    with_base: bool,
) -> Result<(), Cancelled> {
    let ids = ed.pickset_or_select(key!("Select objects"))?;
    let check = ids.clone();
    if let Some(why) = ed.read(move |doc| refusal(doc, &check).map(str::to_owned))? {
        ed.say(why);
        return Ok(());
    }
    let base = if with_base {
        Some(ed.get_point(key!("Specify base point"))?)
    } else {
        None
    };
    let folder = host_dir(ed);
    match ed.read(move |doc| Clipboard::of(doc, folder.as_deref(), &ids, base))? {
        Some(clip) => {
            let clip = Clipboard { from, ..clip };
            let said = Wording::new(key!("Copied %{objects}"), &[])
                .part("objects", crate::text::objects(clip.count()));
            let warning = slot.set(clip, ed.context().get());
            ed.say(said);
            if let Some(warning) = warning {
                ed.say(warning);
            }
        }
        None => ed.say(key!("Nothing to copy")),
    }
    Ok(())
}

fn has_selection(s: &AppState) -> bool {
    !s.selection().is_empty()
}

fn cmd(id: &'static str, label: &'static str, run: fn(&mut AppState)) -> Command<AppState> {
    Command::new(id, label, run)
}

/// The clipboard's commands, for the command table.
pub fn commands() -> Vec<Command<AppState>> {
    vec![
        cmd("edit.copy_clip", "Copy", |s| {
            s.start_copy("COPYCLIP", false)
        })
        .key("Ctrl+C")
        .when(has_selection),
        cmd("edit.cut", "Cut", AppState::cut_to_clipboard)
            .key("Ctrl+X")
            .when(has_selection),
        cmd("edit.copy_base", "Copy with Base Point", |s| {
            s.start_copy("COPYBASE", true)
        })
        .key("Ctrl+Shift+C")
        .transparent(),
        cmd("edit.paste", "Paste", |s| s.paste_clipboard(Paste::At)).key("Ctrl+V"),
        cmd("edit.paste_block", "Paste as Block", |s| {
            s.paste_clipboard(Paste::Block)
        })
        .key("Ctrl+Shift+V"),
        cmd(
            "edit.paste_original",
            "Paste to Original Coordinates",
            |s| s.paste_clipboard(Paste::Original),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn circle(x: f64) -> Entity {
        Entity::Circle {
            center: Point::new(x, 0.0),
            radius: 1.0,
        }
    }

    fn centres(state: &AppState) -> Vec<f64> {
        state
            .session()
            .document()
            .selectable_objects()
            .filter_map(|o| match o.entity {
                Entity::Circle { center, .. } => Some(center.x),
                _ => None,
            })
            .collect()
    }

    fn copy_all(state: &mut AppState) {
        state.select_all();
        let ids: Vec<_> = state.selection().iter().copied().collect();
        state.copy_to_clipboard(&ids, None);
    }

    fn paste_at(state: &mut AppState, how: Paste, at: Point) {
        state.paste_clipboard(how);
        state.settle_command();
        state.answer_point(at);
        state.settle_command();
    }

    #[test]
    fn copy_then_paste_puts_the_lower_left_corner_at_the_point() {
        let mut state = AppState::new();
        state.add_entity(circle(10.0));
        copy_all(&mut state);
        paste_at(&mut state, Paste::At, Point::new(100.0, 0.0));
        // The corner of the circle at 10 is 9; it lands on 100, so the centre on 101.
        assert_eq!(centres(&state), [10.0, 101.0]);
    }

    #[test]
    fn external_svg_pastes_as_an_editable_line_and_undoes_in_one_step() {
        let mut state = AppState::new();
        system::write(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100">
                <path d="M5 10 L17 10" fill="none" stroke="black"/>
            </svg>"#,
        );

        paste_at(&mut state, Paste::At, Point::new(100.0, 20.0));

        let objects = state.session().document().objects();
        assert_eq!(objects.len(), 1);
        let Entity::Line { start, end } = objects[0].entity else {
            panic!("expected an editable line");
        };
        assert_eq!(start, Point::new(100.0, 20.0));
        assert_eq!(end, Point::new(112.0, 20.0));
        state.undo();
        assert!(state.session().document().objects().is_empty());
    }

    #[test]
    fn paste_to_original_coordinates_lands_where_it_was_copied() {
        let mut state = AppState::new();
        state.add_entity(circle(10.0));
        copy_all(&mut state);
        state.paste_clipboard(Paste::Original);
        assert_eq!(centres(&state), [10.0, 10.0]);
        state.undo();
        assert_eq!(centres(&state), [10.0]);
    }

    #[test]
    fn paste_as_block_makes_one_reference_to_a_new_block() {
        let mut state = AppState::new();
        state.add_entity(circle(0.0));
        state.add_entity(circle(5.0));
        copy_all(&mut state);
        paste_at(&mut state, Paste::Block, Point::new(50.0, 50.0));
        let document = state.session().document();
        assert_eq!(document.blocks().len(), 1);
        assert_eq!(document.blocks()[0].entities.len(), 2);
        assert_eq!(document.objects().len(), 3);
    }

    #[test]
    fn cut_removes_the_selection_and_paste_brings_it_back() {
        let mut state = AppState::new();
        state.add_entity(circle(0.0));
        state.select_all();
        state.cut_to_clipboard();
        assert!(centres(&state).is_empty());
        paste_at(&mut state, Paste::At, Point::new(-1.0, -1.0));
        assert_eq!(centres(&state), [0.0]);
    }

    #[test]
    fn a_drawing_copied_in_another_window_pastes_here() {
        let mut state = AppState::new();
        state.add_entity(circle(10.0));
        copy_all(&mut state);
        let text = system::read().unwrap();
        // Another window's copy is on the system clipboard, and this one has
        // never copied anything.
        let mut other = AppState::new();
        system::write(&text);
        other.paste_clipboard(Paste::Original);
        assert_eq!(centres(&other), [10.0]);
    }

    #[test]
    fn text_from_another_program_leaves_the_last_copy_in_place() {
        let mut state = AppState::new();
        state.add_entity(circle(10.0));
        copy_all(&mut state);
        system::write("just some words");
        state.paste_clipboard(Paste::Original);
        assert_eq!(centres(&state), [10.0, 10.0]);
    }

    #[test]
    fn an_empty_clipboard_says_so() {
        let mut state = AppState::new();
        system::write("");
        state.paste_clipboard(Paste::At);
        assert_eq!(state.message, "The clipboard is empty");
        assert!(!state.command_running());
    }

    #[test]
    fn pasting_into_another_drawing_works() {
        let mut state = AppState::new();
        state.add_entity(circle(0.0));
        copy_all(&mut state);
        state.new_document();
        state.paste_clipboard(Paste::Original);
        assert_eq!(centres(&state), [0.0]);
    }
}
