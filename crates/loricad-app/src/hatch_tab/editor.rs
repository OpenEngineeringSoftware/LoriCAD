//! The Hatch Editor tab: HATCH's own tab, shown again while hatches and
//! nothing else are selected, to change them (`ribbon_def/hatch.rs`, drawn by
//! `hatch_tab_ui.rs`), as AutoCAD's.
//!
//! No command runs: each change is made at once on every hatch selected, as
//! one undo step, and changes only what was asked, so hatches that differ
//! otherwise stay different and a pattern no catalogue has keeps its lines.
//! What HATCH remembers for the next hatch is left alone. Only the origin and
//! new areas are asked for on the drawing (`cmd/hatch_editor_cmd.rs`).

use loricad_commands::ModifyEntities;
use loricad_core::hatch::{tinted, HatchFill, HatchStyle};
use loricad_core::{Ccs, Entity, EntityId, HatchEntity};
use loricad_ui::key;

use crate::content_library::LibraryHandle;
use crate::hatch_cmd::{PICK, SELECT};
use crate::hatch_edit::{edited, read_settings};
use crate::hatch_editor_cmd::{add_areas, separate, set_origin, STEP};
use crate::hatch_gradient::GradientMemory;
use crate::hatch_memory::{note_used, FillChoice, Memory};
use crate::hatch_tab::{HatchTabEdit, Stage};
use crate::properties::{with_value, Field};
use crate::ribbon_def::HatchTab;
use crate::state::AppState;

/// The name the buttons' prompts run under.
pub(crate) const HATCHEDIT: &str = "HATCHEDIT";

/// The settings the tab shows: HATCH's remembered ones while it runs, else
/// those of the hatches selected. A number they do not share is `NaN`.
#[derive(Clone, Debug)]
pub struct Shown {
    pub memory: Memory,
    /// The hatches have fills of the same sort but not the same one.
    pub fill_varies: bool,
    /// The hatches have fills of different sorts (a pattern and a gradient).
    pub mixed: bool,
    /// `None` when the hatches do not share it.
    pub style: Option<HatchStyle>,
    /// Whether Associative can be changed: a hatch that follows no object
    /// does not know which to follow.
    pub associable: bool,
    /// The Separate hatches switch, for the hatches HATCH is to make.
    pub separate: Option<bool>,
}

impl Shown {
    fn new(memory: Memory, associable: bool) -> Self {
        Shown {
            style: Some(memory.style),
            memory,
            fill_varies: false,
            mixed: false,
            associable,
            separate: None,
        }
    }

    /// Takes in the settings of another hatch.
    fn join(&mut self, other: &Memory) {
        fn share(mine: &mut f64, other: f64) {
            if *mine != other {
                *mine = f64::NAN;
            }
        }
        let mine = &mut self.memory;
        self.mixed |= std::mem::discriminant(&mine.fill) != std::mem::discriminant(&other.fill);
        self.fill_varies |= mine.fill != other.fill;
        share(&mut mine.angle, other.angle);
        share(&mut mine.scale, other.scale);
        share(&mut mine.spacing, other.spacing);
        share(&mut mine.gradient.angle, other.gradient.angle);
        mine.double &= other.double;
        mine.gradient.centered &= other.gradient.centered;
        self.style = self.style.filter(|s| *s == other.style);
    }
}

/// What a change is read with.
struct Reading<'a> {
    ccs: Ccs,
    metric: bool,
    library: &'a LibraryHandle,
    /// HATCH's settings, for what a new kind of fill does not say.
    base: Memory,
    /// The gradient the tab shows.
    gradient: GradientMemory,
}

impl Reading<'_> {
    /// `entity`, the hatch `h`, with `edit` made; `None` if it does not apply.
    fn changed(&self, entity: &Entity, h: &HatchEntity, edit: &HatchTabEdit) -> Option<Entity> {
        use HatchTabEdit as E;
        let flag = |on: bool| f64::from(u8::from(on));
        match edit {
            E::Scale(v) => with_value(entity, Field::Scale, *v),
            E::Spacing(v) => with_value(entity, Field::Spacing, *v),
            E::Double(on) => with_value(entity, Field::Double, flag(*on)),
            E::Centered(on) => with_value(entity, Field::Centered, flag(*on)),
            E::Style(s) => with_value(entity, Field::HatchStyle, s.code() as f64),
            E::Angle(a) => {
                let world = self.ccs.angle_to_world(*a);
                with_value(entity, Field::Angle, world.to_degrees())
            }
            E::Associative(false) => Some(Entity::Hatch(Box::new(h.detached()))),
            E::Colors { one, colors, tint } => {
                let next = self.coloured(h, *one, *colors, *tint)?;
                Some(Entity::Hatch(Box::new(next)))
            }
            E::Pattern(name) => {
                let fill = Memory::choice_named_in(name, self.library)?;
                let mut settings = read_settings(h, self.base.clone(), self.ccs);
                settings.drawing = None;
                settings.set_fill(fill);
                let next = edited(h, &settings, self.ccs, self.metric, self.library).ok()?;
                Some(Entity::Hatch(Box::new(next)))
            }
            E::Separate(_)
            | E::Associative(true)
            | E::PickPoints
            | E::SelectObjects
            | E::Origin
            | E::Close => None,
        }
    }

    /// `h` with the gradient colours that were changed in the tab: the others
    /// stay, which gradients selected together may not share.
    fn coloured(
        &self,
        h: &HatchEntity,
        one: bool,
        colors: [[u8; 3]; 2],
        tint: f64,
    ) -> Option<HatchEntity> {
        let HatchFill::Gradient(old) = &h.fill else {
            return None;
        };
        let mut g = GradientMemory::of(old);
        let was = &self.gradient;
        for (i, color) in colors.into_iter().enumerate() {
            if color != was.colors[i] {
                g.colors[i] = color;
            }
        }
        if tint != was.tint {
            g.tint = tint;
        }
        if one != was.one_color {
            if g.one_color && !one {
                // The second colour is the one the tint was giving.
                g.colors[1] = tinted(g.colors[0], g.tint);
            }
            g.one_color = one;
        }
        let mut next = h.clone();
        next.fill = HatchFill::Gradient(g.gradient(old.angle));
        Some(next)
    }
}

impl AppState {
    /// The hatches selected, when nothing else is.
    fn selected_hatches(&self) -> Option<Vec<(EntityId, &Entity, &HatchEntity)>> {
        let doc = &self.docs[self.active];
        if self.home || doc.selection.is_empty() {
            return None;
        }
        let document = doc.session.document();
        let hatch = |&id| match document.get(id) {
            Some(e @ Entity::Hatch(h)) => Some((id, e, &**h)),
            _ => None,
        };
        doc.selection.iter().map(hatch).collect()
    }

    /// The hatch tab wanted while the ribbon has the tab `now`. The editor
    /// stays while a command runs on the hatches, not dropped and opened
    /// again around it.
    pub fn hatch_tab_wanted(&self, now: Option<HatchTab>) -> Option<HatchTab> {
        if self.hatching() {
            Some(HatchTab::Creation)
        } else if self.command_running() {
            now.filter(|tab| *tab == HatchTab::Editor)
        } else {
            self.selected_hatches().map(|_| HatchTab::Editor)
        }
    }

    /// The settings the tab shows, if there is anything to show.
    pub fn hatch_shown(&self) -> Option<Shown> {
        let base = self.defaults().hatch.get();
        if self.hatching() {
            let separate = Some(base.separate);
            return Some(Shown {
                separate,
                ..Shown::new(base, true)
            });
        }
        let hatches = self.selected_hatches()?;
        let ccs = self.session().document().ccs();
        let (first, rest) = hatches.split_first()?;
        let follows = hatches.iter().any(|(.., h)| h.associative);
        let mut settings = read_settings(first.2, base, ccs);
        settings.associative = follows;
        let mut shown = Shown::new(settings.clone(), follows);
        for (.., h) in rest {
            settings = read_settings(h, settings, ccs);
            shown.join(&settings);
        }
        Some(shown)
    }

    /// Whether the settings of the hatches selected can be changed now.
    pub(crate) fn hatch_editor_ready(&self) -> bool {
        !self.command_running() && self.selected_hatches().is_some()
    }

    /// Whether areas can be added now: to one hatch only, or being added.
    pub fn hatch_areas_ready(&self) -> bool {
        if self.hatching() {
            return self.hatch_tab_ready();
        }
        self.hatch_stage() != Stage::Other
            || (!self.command_running() && self.selected_hatches().is_some_and(|h| h.len() == 1))
    }

    /// Whether a hatch selected has several boundaries, which may be areas to
    /// take apart (or islands: only the command looks).
    pub fn hatch_separable(&self) -> bool {
        let several = |h: &HatchEntity| h.loops.len() > 1;
        let hatches = self.selected_hatches();
        !self.command_running() && hatches.is_some_and(|all| all.iter().any(|(.., h)| several(h)))
    }

    /// Whether a hatch selected has a pattern, which has an origin.
    pub(crate) fn hatch_editor_has_origin(&self) -> bool {
        self.selected_hatches().is_some_and(|hatches| {
            let pattern = |h: &HatchEntity| matches!(h.fill, HatchFill::Pattern(_));
            hatches.iter().any(|(.., h)| pattern(h))
        })
    }

    /// Make `edit` on the hatches selected, or answer the prompt of the
    /// areas being added to one.
    pub(crate) fn hatch_editor(&mut self, edit: HatchTabEdit) {
        if self.command_running() {
            match (edit, self.hatch_stage()) {
                (_, Stage::Other) => {}
                (HatchTabEdit::Close, _) => self.answer_enter(),
                (HatchTabEdit::PickPoints, Stage::Selecting) => self.answer_keyword(PICK),
                (HatchTabEdit::SelectObjects, Stage::Picking) => self.answer_keyword(SELECT),
                _ => {}
            }
            return;
        }
        let Some(hatches) = self.selected_hatches() else {
            return;
        };
        let ids: Vec<EntityId> = hatches.iter().map(|(id, ..)| *id).collect();
        match edit {
            HatchTabEdit::Close => self.click_select(None, false),
            HatchTabEdit::Origin => {
                self.start_command(HATCHEDIT, move |ed| set_origin(ed, ids));
            }
            HatchTabEdit::Separate(_) => {
                self.start_command(HATCHEDIT, move |ed| separate(ed, ids));
            }
            HatchTabEdit::PickPoints | HatchTabEdit::SelectObjects => {
                let objects = edit == HatchTabEdit::SelectObjects;
                if let [id] = ids[..] {
                    self.start_command(HATCHEDIT, move |ed| add_areas(ed, id, objects));
                }
            }
            edit => self.change_hatches(&edit),
        }
    }

    fn change_hatches(&mut self, edit: &HatchTabEdit) {
        let defaults = self.defaults().clone();
        let (Some(hatches), Some(shown)) = (self.selected_hatches(), self.hatch_shown()) else {
            return;
        };
        let document = self.session().document();
        let reading = Reading {
            ccs: document.ccs(),
            metric: document.units().metric(),
            library: &defaults.library,
            base: defaults.hatch.get(),
            gradient: shown.memory.gradient,
        };
        let changes: Vec<(EntityId, Entity)> = hatches
            .into_iter()
            .filter_map(|(id, e, h)| Some((id, reading.changed(e, h, edit)?)).filter(|c| c.1 != *e))
            .collect();
        if changes.is_empty() {
            return;
        }
        self.perform(ModifyEntities::new(STEP.to_owned(), changes));
        if let HatchTabEdit::Pattern(name) = edit {
            note_used(&defaults.library, &FillChoice::Named(name.to_uppercase()));
        }
        self.set_message(key!("Hatch changed."));
    }
}

#[cfg(test)]
#[path = "editor_tests.rs"]
mod tests;
