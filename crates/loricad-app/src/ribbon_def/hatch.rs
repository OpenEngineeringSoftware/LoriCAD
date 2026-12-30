//! The contextual Hatch Creation tab, shown after the usual tabs while HATCH
//! runs, and opened at once, as in AutoCAD 2020. Its panels are AutoCAD's,
//! in another order: Boundaries, Properties, Origin, Options, Pattern (a
//! gallery of the patterns, as wide as the ribbon leaves room for) and Close
//! (its button is Finish). The gallery and the fields are drawn by the app
//! in slots (`hatch_tab_ui.rs`); the buttons run the commands below, which
//! answer HATCH's prompts (`hatch_tab.rs`).
//!
//! The Hatch Editor tab, shown while hatches and nothing else are selected, is
//! the same tab under another title (`hatch_tab/editor.rs`), with a Separate button
//! where creation has a switch.

use loricad_commands::Command;
use loricad_ui::icons;
use loricad_ui::ribbon::{Column, Item, Panel, Ribbon, Tab};

use crate::hatch_tab::{HatchTabEdit, Stage};
use crate::state::AppState;

/// The title of the contextual tab shown while HATCH runs.
pub const HATCH_CREATION_TAB: &str = "Hatch Creation";
/// The title of the contextual tab shown while hatches are selected.
pub const HATCH_EDITOR_TAB: &str = "Hatch Editor";

/// The two uses of the tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HatchTab {
    Creation,
    Editor,
}

impl HatchTab {
    pub fn title(self) -> &'static str {
        match self {
            HatchTab::Creation => HATCH_CREATION_TAB,
            HatchTab::Editor => HATCH_EDITOR_TAB,
        }
    }
}

/// The slot of the pattern gallery.
pub const PATTERN_GALLERY: &str = "hatch.patterns";
/// The slot of the scale (or spacing), angle and Double fields.
pub const PROPERTIES: &str = "hatch.properties";
/// The slot of the Associative switch and the island detection list.
pub const OPTIONS: &str = "hatch.options";

/// Room for the gallery: five swatches a row and the button that enlarges it.
pub const GALLERY_W: f32 = 196.0;
const PROPERTIES_W: f32 = 204.0;
const OPTIONS_W: f32 = 150.0;

pub(super) fn tab(kind: HatchTab) -> Tab {
    let slot = |id, width| Column::Slot { id, width };
    let mut options = vec![slot(OPTIONS, OPTIONS_W)];
    if kind == HatchTab::Editor {
        options.push(Column::Large(Item::new(
            "hatch.separate",
            "Separate",
            icons::GROUP_UNGROUP,
        )));
    }
    Tab {
        title: kind.title(),
        panels: vec![
            Panel {
                title: "Boundaries",
                columns: vec![
                    Column::Large(Item::new(
                        "hatch.pick_points",
                        "Pick Points",
                        icons::HATCH_PICK_POINTS,
                    )),
                    Column::Large(Item::new(
                        "hatch.select",
                        "Select Objects",
                        icons::HATCH_SELECT,
                    )),
                ],
                ..Default::default()
            },
            Panel {
                title: "Properties",
                columns: vec![slot(PROPERTIES, PROPERTIES_W)],
                ..Default::default()
            },
            Panel {
                title: "Origin",
                columns: vec![Column::Large(Item::new(
                    "hatch.set_origin",
                    "Set Origin",
                    icons::HATCH_SET_ORIGIN,
                ))],
                ..Default::default()
            },
            Panel {
                title: "Options",
                columns: options,
                ..Default::default()
            },
            Panel {
                title: "Pattern",
                columns: vec![Column::Stretch {
                    id: PATTERN_GALLERY,
                    width: GALLERY_W,
                }],
                ..Default::default()
            },
            Panel {
                title: "Close",
                columns: vec![Column::Large(Item::new(
                    "hatch.finish",
                    "Finish",
                    icons::HATCH_FINISH,
                ))],
                ..Default::default()
            },
        ],
        contextual: true,
        collapse_first: vec!["Origin", "Options"],
    }
}

/// Both hatch tabs, for what a ribbon file may name.
pub(super) fn all() -> Vec<Tab> {
    vec![tab(HatchTab::Creation), tab(HatchTab::Editor)]
}

/// `ribbon` with the hatch tab `kind` last.
pub fn with_hatch_tab(mut ribbon: Ribbon, kind: HatchTab) -> Ribbon {
    ribbon.tabs.push(tab(kind));
    ribbon
}

/// The hatch tab `ribbon` has, if any.
pub fn hatch_tab(ribbon: &Ribbon) -> Option<HatchTab> {
    let has = |kind: &HatchTab| ribbon.tabs.iter().any(|t| t.title == kind.title());
    [HatchTab::Creation, HatchTab::Editor].into_iter().find(has)
}

/// The tab to show once the ribbon changes from `from` (showing tab `active`)
/// to `to`, where `otherwise` is the tab `tab_after_change` chose. A hatch
/// tab opens on itself, noting in `before` the tab it covered; when it goes,
/// that tab comes back. One that takes the other's place keeps what it noted.
pub fn tab_after_hatch(
    active: usize,
    otherwise: usize,
    from: &Ribbon,
    to: &Ribbon,
    before: &mut Option<&'static str>,
) -> usize {
    let showing = from.tabs.get(active).map(|t| t.title);
    match (hatch_tab(from), hatch_tab(to)) {
        (was, Some(is)) if was != Some(is) => {
            if was.is_none() || showing != was.map(HatchTab::title) {
                *before = showing;
            }
            to.tabs.len().saturating_sub(1)
        }
        (Some(was), None) => {
            let was_on_it = showing == Some(was.title());
            let back = before.take().filter(|_| was_on_it);
            back.and_then(|title| to.tabs.iter().position(|t| t.title == title))
                .unwrap_or(otherwise)
        }
        _ => otherwise,
    }
}

/// The tabs' buttons, for the command table. They run while HATCH does, or
/// on the hatches selected.
pub fn commands() -> Vec<Command<AppState>> {
    let button = |id, label, run: fn(&mut AppState)| Command::new(id, label, run).transparent();
    vec![
        button("hatch.pick_points", "Pick Points", |s| {
            s.hatch_tab(HatchTabEdit::PickPoints)
        })
        .when(AppState::hatch_areas_ready)
        .checked(|s| s.hatch_stage() == Stage::Picking),
        button("hatch.select", "Select Objects", |s| {
            s.hatch_tab(HatchTabEdit::SelectObjects)
        })
        .when(AppState::hatch_areas_ready)
        .checked(|s| s.hatch_stage() == Stage::Selecting),
        button("hatch.set_origin", "Set Origin", |s| {
            s.hatch_tab(HatchTabEdit::Origin)
        })
        .when(|s| s.hatch_tab_ready() && s.hatch_origin_applies()),
        button("hatch.separate", "Separate", |s| {
            s.hatch_tab(HatchTabEdit::Separate(true))
        })
        .when(AppState::hatch_separable),
        button("hatch.finish", "Finish", |s| {
            s.hatch_tab(HatchTabEdit::Close)
        })
        .when(|s| s.hatch_tab_ready() || s.hatch_stage() != Stage::Other),
    ]
}
