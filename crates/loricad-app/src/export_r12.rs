//! Export DXF R12: a copy of the drawing for old software and machines that
//! read nothing newer. It is a command of its own rather than a type in the
//! file dialog, which returns only a path: both types end in `.dxf`. Export
//! DXF, the ordinary export, is registered here beside it.

use loricad_commands::{Command, Wording};
use loricad_core::EntityKind;
use loricad_files::{r12_refusals, FileFormat, R12Format, R12Refusal};
use loricad_ui::key;

use crate::files::same_file;
use crate::state::AppState;

pub fn commands() -> Vec<Command<AppState>> {
    let run = |s: &mut AppState| {
        s.export_dxf_r12();
    };
    vec![
        Command::new("file.export_dxf", key!("Export DXF"), |s| {
            s.export_dxf();
        }),
        Command::new("file.export_dxf_r12", key!("Export DXF R12"), run)
            .when(|s| s.has_drawings() && s.docs[s.active].lcblock.is_none()),
    ]
}

/// "3 hatches": how many there are of something R12 cannot hold.
fn counted(refusal: R12Refusal, count: usize) -> Wording {
    let kind = match refusal {
        R12Refusal::Objects(kind) => kind,
        R12Refusal::Layouts => {
            return Wording::count(
                count,
                key!("%{count} layout with objects on its sheet"),
                key!("%{count} layouts with objects on their sheets"),
            )
        }
    };
    let (one, many) = match kind {
        EntityKind::AttributeDefinition => (
            key!("%{count} attribute definition"),
            key!("%{count} attribute definitions"),
        ),
        EntityKind::Insert => (
            key!("%{count} block reference"),
            key!("%{count} block references"),
        ),
        EntityKind::Xline => (
            key!("%{count} construction line"),
            key!("%{count} construction lines"),
        ),
        EntityKind::Dimension => (key!("%{count} dimension"), key!("%{count} dimensions")),
        EntityKind::Ellipse => (key!("%{count} ellipse"), key!("%{count} ellipses")),
        EntityKind::Xref => (
            key!("%{count} external reference"),
            key!("%{count} external references"),
        ),
        EntityKind::Hatch => (key!("%{count} hatch"), key!("%{count} hatches")),
        EntityKind::Leader => (key!("%{count} leader"), key!("%{count} leaders")),
        EntityKind::MLeader => (key!("%{count} multileader"), key!("%{count} multileaders")),
        EntityKind::Image => (key!("%{count} image"), key!("%{count} images")),
        EntityKind::Ray => (key!("%{count} ray"), key!("%{count} rays")),
        EntityKind::Spline => (key!("%{count} spline"), key!("%{count} splines")),
        EntityKind::Table => (key!("%{count} table"), key!("%{count} tables")),
        EntityKind::Text => (key!("%{count} text"), key!("%{count} texts")),
        _ => return crate::text::objects(count),
    };
    Wording::count(count, one, many)
}

impl AppState {
    /// Write a copy of the active drawing as DXF R12. What R12 cannot hold
    /// is told before a file name is asked for, and nothing is written.
    pub fn export_dxf_r12(&mut self) -> bool {
        self.ask_file(Self::choose_export_r12).unwrap_or(false)
    }

    fn choose_export_r12(&mut self, pass: crate::picker::Cleared) -> bool {
        let doc = &self.docs[self.active];
        let refused = r12_refusals(doc.drawing().document());
        if !refused.is_empty() {
            let list = refused.into_iter().map(|(what, n)| counted(what, n));
            let list = Wording::joined(", ", list.collect());
            let text = key!("DXF R12 cannot hold this drawing: %{list}. Use Export DXF instead.");
            self.tell(Wording::new(text, &[]).part("list", list));
            return false;
        }
        let suggested = format!("{}-R12.dxf", doc.title);
        let directory = self.folder_for_dialogs(doc.source_path());
        let Some(chosen) = self.picker.with(pass).save(
            "Export DXF R12",
            &suggested,
            directory.as_deref(),
            (R12Format.name(), R12Format.extensions()),
        ) else {
            return false;
        };
        let is_dxf = chosen
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("dxf"));
        let path = if is_dxf {
            chosen
        } else {
            chosen.with_extension("dxf")
        };
        // The copy is poorer than the drawing: it never takes its place.
        let source = self.docs[self.active].source_path();
        if source.is_some_and(|p| same_file(p, &path)) {
            self.tell(
                key!("The R12 copy cannot replace the open drawing. Choose another name.")
                    .to_owned(),
            );
            return false;
        }
        self.begin_export_in(Some(&R12Format), self.active, &path);
        true
    }
}

#[cfg(test)]
mod tests {
    use loricad_core::{Entity, MText, Point, TextStyleId};

    use super::*;
    use crate::picker::{Script, ScriptedPicker};

    fn drawing() -> (AppState, Script) {
        let mut state = AppState::new();
        let script = Script::default();
        state.picker = Box::new(ScriptedPicker(script.clone()));
        state.add_entity(Entity::Line {
            start: Point::new(0.0, 0.0),
            end: Point::new(5.0, 0.0),
        });
        (state, script)
    }

    #[test]
    fn a_plain_drawing_is_written_as_r12_and_stays_its_own() {
        let dir = tempfile::tempdir().unwrap();
        let (mut state, script) = drawing();
        script.will_save_to(Some(dir.path().join("cut")));
        assert!(state.export_dxf_r12());
        assert_eq!(script.suggested(), ["Drawing1-R12.dxf"]);
        assert_eq!(script.filters(), ["AutoCAD R12 DXF"]);
        let bytes = std::fs::read(dir.path().join("cut.dxf")).unwrap();
        assert!(String::from_utf8_lossy(&bytes).contains("AC1009"));
        assert!(state.docs[0].path.is_none() && state.docs[0].is_modified());
    }

    #[test]
    fn what_r12_cannot_hold_is_listed_before_a_name_is_asked() {
        let (mut state, script) = drawing();
        for _ in 0..2 {
            let at = Point::new(0.0, 0.0);
            let text = MText::new(at, 2.5, "x", TextStyleId::STANDARD);
            state.add_entity(Entity::MText(Box::new(text)));
        }
        assert!(!state.export_dxf_r12());
        assert!(script.suggested().is_empty(), "no dialog");
        assert_eq!(
            state.message,
            "DXF R12 cannot hold this drawing: 2 texts. Use Export DXF instead."
        );
    }

    #[test]
    fn the_r12_copy_never_replaces_the_open_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("plan.dxf");
        let (mut state, script) = drawing();
        loricad_files::save(&path, state.session().document()).unwrap();
        let before = std::fs::read(&path).unwrap();
        assert!(String::from_utf8_lossy(&before).contains("AC1015"));
        state.open_path(&path);
        script.will_save_to(Some(path.clone()));
        assert!(!state.export_dxf_r12());
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }
}
