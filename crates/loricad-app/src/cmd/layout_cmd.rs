//! LAYOUT, MVIEW and VPSCALE. The sheet maths is in `loricad_core::layout`; these
//! only ask and record one undo step (`SetLayouts`, and the viewports as
//! objects of their sheet).

use loricad_commands::{
    AddCopies, Answer, Cancelled, Editor, Options, PointOptions, RemoveEntities, SetLayouts,
};
use loricad_core::{
    format_scale, parse_scale, Entity, EntityId, LayerId, Layout, LayoutId, Point, Viewport,
    ViewportId, PAPER_SIZES,
};

use crate::defaults::EditorDefaults;
use crate::layouts::with_viewport;
use loricad_commands::Wording;
use loricad_ui::key;

/// LAYOUT: Copy, Delete, New or Rename a layout, by name. Entering one is
/// done from its tab (or `MSPACE` once there); a command cannot change tabs.
pub fn layout_command(ed: &mut Editor, current: Option<LayoutId>) -> Result<(), Cancelled> {
    let option = ed.get_keyword(
        Options::<String>::new(key!("Enter layout option"))
            .keyword("Copy", "C")
            .keyword("Delete", "D")
            .keyword("New", "N")
            .keyword("Rename", "R")
            .default("New".to_owned()),
    )?;
    if option == "New" {
        let name = ed.get_string(Options::<String>::new(key!("Enter new layout name")))?;
        let margin = ed.defaults().plot_margins.get();
        return edit_layouts(ed, "New layout", move |doc| {
            let name = checked_name(doc, &name, None)?;
            let (_, width, height) = PAPER_SIZES[0];
            let mut layouts = doc.layouts().to_vec();
            let (layout, viewport) = new_sheet(doc, name, (width, height), margin);
            let id = layout.id;
            layouts.push(layout);
            Ok(Edit {
                new_viewports: vec![(id, viewport)],
                ..Edit::layouts(layouts)
            })
        });
    }
    let target = ed.get_string(named_layout(&option, current, ed)?)?;
    match option.as_str() {
        "Delete" => edit_layouts(ed, "Delete layout", move |doc| {
            let id = find(doc, &target)?;
            let mut layouts = doc.layouts().to_vec();
            layouts.retain(|l| l.id != id);
            Ok(Edit {
                remove: doc.objects_of_layout(id),
                ..Edit::layouts(layouts)
            })
        }),
        "Copy" => {
            let name = ed.get_string(Options::<String>::new(key!("Enter name of the copy")))?;
            edit_layouts(ed, "Copy layout", move |doc| {
                let id = find(doc, &target)?;
                let name = checked_name(doc, &name, None)?;
                let mut layouts = doc.layouts().to_vec();
                let copy = doc
                    .copied_layout(id, name)
                    .ok_or(key!("The layout is gone."))?;
                let drawn = (id, copy.id);
                layouts.push(copy);
                Ok(Edit {
                    add: Some(drawn),
                    ..Edit::layouts(layouts)
                })
            })
        }
        _ => {
            let name = ed.get_string(Options::<String>::new(key!("Enter new layout name")))?;
            edit_layouts(ed, "Rename layout", move |doc| {
                let id = find(doc, &target)?;
                let name = checked_name(doc, &name, Some(id))?;
                let mut layouts = doc.layouts().to_vec();
                for layout in layouts.iter_mut().filter(|l| l.id == id) {
                    layout.name = name.clone();
                }
                Ok(Edit::layouts(layouts))
            })
        }
    }
}

/// The question "Enter name of layout to delete `<Layout1>`".
fn named_layout(
    option: &str,
    current: Option<LayoutId>,
    ed: &Editor,
) -> Result<Options<String>, Cancelled> {
    let default = ed.read(move |doc| {
        current
            .and_then(|id| doc.layout(id))
            .map(|l| l.name.clone())
    })?;
    let options = Options::<String>::new(match option {
        "Copy" => key!("Enter name of layout to copy"),
        "Delete" => key!("Enter name of layout to delete"),
        _ => key!("Enter name of layout to rename"),
    });
    Ok(match default {
        Some(name) => options.default(name),
        None => options,
    })
}

fn find(doc: &loricad_core::Document, name: &str) -> Result<LayoutId, String> {
    doc.layouts()
        .iter()
        .find(|l| l.name.eq_ignore_ascii_case(name.trim()))
        .map(|l| l.id)
        .ok_or_else(|| format!("There is no layout called \"{}\".", name.trim()))
}

fn checked_name(
    doc: &loricad_core::Document,
    name: &str,
    except: Option<LayoutId>,
) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        Err(key!("A layout needs a name.").to_owned())
    } else if doc.layout_name_taken(name, except) {
        Err(format!("A layout called \"{name}\" already exists."))
    } else {
        Ok(name.to_owned())
    }
}

/// A new layout with `margin` all round, and its viewport.
pub(crate) fn new_sheet(
    doc: &loricad_core::Document,
    name: String,
    (width, height): (f64, f64),
    margin: f64,
) -> (Layout, Viewport) {
    let (mut layout, viewport) = doc.new_layout(name, width, height);
    let shift = layout.set_margins_keeping_paper([margin; 4]);
    (layout, viewport.moved_by(shift.x, shift.y))
}

/// What a layout command changes: the list of layouts, the sheet objects to
/// remove (a deleted layout's), sheet objects to add to a layout (a copy's),
/// viewports changed and viewports added.
#[derive(Default)]
struct Edit {
    layouts: Option<Vec<Layout>>,
    remove: Vec<EntityId>,
    add: Option<(LayoutId, LayoutId)>,
    viewports: Vec<(EntityId, Entity)>,
    new_viewports: Vec<(LayoutId, Viewport)>,
}

impl Edit {
    fn layouts(layouts: Vec<Layout>) -> Self {
        Self {
            layouts: Some(layouts),
            ..Self::default()
        }
    }

    fn viewports(viewports: Vec<(EntityId, Entity)>) -> Self {
        Self {
            viewports,
            ..Self::default()
        }
    }
}

/// Record `viewport` as a new object of sheet `layout`, on the current layer.
pub(crate) fn add_viewport(
    tx: &mut loricad_commands::Transaction<'_>,
    name: &str,
    layout: LayoutId,
    viewport: Viewport,
) {
    let attrs = tx.document().new_object_attributes();
    let entity = Entity::Viewport(Box::new(viewport));
    tx.perform(AddCopies::new(name, vec![(entity, attrs)]).in_layout(Some(layout)));
}

/// Run `build` on the drawing, then record what it asks for as one undo step;
/// a refusal is said and changes nothing.
fn edit_layouts(
    ed: &Editor,
    name: &'static str,
    build: impl FnOnce(&loricad_core::Document) -> Result<Edit, String> + Send + 'static,
) -> Result<(), Cancelled> {
    let refusal = ed.transaction(name, move |tx| match build(tx.document()) {
        Ok(edit) => {
            if !edit.remove.is_empty() {
                tx.perform(RemoveEntities::new(edit.remove));
            }
            if let Some(layouts) = edit.layouts {
                tx.perform(SetLayouts::new(name, layouts));
            }
            if let Some((source, target)) = edit.add {
                copy_sheet_into(tx, source, target);
            }
            for (id, entity) in edit.viewports {
                tx.modify(id, move |_| entity);
            }
            for (layout, viewport) in edit.new_viewports {
                add_viewport(tx, name, layout, viewport);
            }
            Ok(None)
        }
        Err(why) => Ok(Some(why)),
    })?;
    if let Some(why) = refusal {
        ed.say(why);
    }
    Ok(())
}

/// Copy the objects of the `source` sheet onto the `target` one, whose
/// viewports (copied before) then take the copies of their outline objects.
pub(crate) fn copy_sheet_into(
    tx: &mut loricad_commands::Transaction<'_>,
    source: LayoutId,
    target: LayoutId,
) {
    let doc = tx.document();
    let originals = doc.objects_of_layout(source);
    if originals.is_empty() {
        return;
    }
    tx.perform(
        AddCopies::new("Copy layout", doc.copied_sheet_objects(source))
            .with_sources(originals.clone())
            .in_layout(Some(target)),
    );
    let copies = tx.document().objects_of_layout(target);
    crate::viewport_frames::relink(tx, &originals, &copies);
}

/// VPLAYER: freeze or thaw layers in one viewport (the active or picked one)
/// or in all the layout's viewports; Reset thaws everything. Model space and
/// other viewports still show a layer frozen here.
pub fn vplayer(
    ed: &mut Editor,
    layout: LayoutId,
    current: Option<ViewportId>,
) -> Result<(), Cancelled> {
    let option = ed.get_keyword(
        Options::<String>::new(key!("Enter an option"))
            .keyword("Freeze", "F")
            .keyword("Thaw", "T")
            .keyword("Reset", "R")
            .default("Freeze".to_owned()),
    )?;
    let names = if option == "Reset" {
        String::new()
    } else {
        ed.get_string(Options::<String>::new(if option == "Thaw" {
            key!("Enter layer name(s) to thaw, separated by commas, or * for all")
        } else {
            key!("Enter layer name(s) to freeze, separated by commas, or * for all")
        }))?
    };
    let all = match current {
        Some(_) => {
            let scope = ed.get_keyword(
                Options::<String>::new(key!("Viewports"))
                    .keyword("Current", "C")
                    .keyword("All", "A")
                    .default("Current".to_owned()),
            )?;
            scope == "All"
        }
        None => true,
    };
    edit_layouts(ed, "VPLAYER", move |doc| {
        let layers = if option == "Reset" {
            Vec::new()
        } else {
            resolve_layers(doc, &names)?
        };
        doc.layout(layout).ok_or(key!("The layout is gone."))?;
        let mut changes = Vec::new();
        for (id, vp) in doc.viewports(layout) {
            if !(all || Some(id) == current) {
                continue;
            }
            let mut vp = vp.clone();
            match option.as_str() {
                "Reset" => vp.frozen.clear(),
                "Freeze" => vp.set_frozen(&layers, true),
                _ => vp.set_frozen(&layers, false),
            }
            changes.push((id, Entity::Viewport(Box::new(vp))));
        }
        Ok(Edit::viewports(changes))
    })
}

/// Layers named in a comma-separated list (`*` is all of them), ignoring case.
fn resolve_layers(doc: &loricad_core::Document, names: &str) -> Result<Vec<LayerId>, String> {
    let mut found = Vec::new();
    for name in names.split(',').map(str::trim).filter(|n| !n.is_empty()) {
        if name == "*" {
            found.extend(doc.layers().iter().map(|l| l.id));
            continue;
        }
        let layer = doc
            .layers()
            .iter()
            .find(|l| l.name.eq_ignore_ascii_case(name))
            .ok_or_else(|| format!("There is no layer called \"{name}\"."))?;
        found.push(layer.id);
    }
    if found.is_empty() {
        return Err(key!("Name at least one layer.").to_owned());
    }
    Ok(found)
}

/// MVIEW: two corners make a viewport on the sheet showing the whole drawing.
/// Object and Polygonal make one of another shape (`vpclip_cmd`).
pub fn mview(ed: &mut Editor, layout: LayoutId) -> Result<(), Cancelled> {
    let first = PointOptions::new(key!("Specify first corner of viewport"))
        .keyword("Object", "O")
        .keyword("Polygonal", "P");
    let a = match ed.ask_point(first)? {
        Answer::Value(a) => a,
        Answer::Keyword(k) => return crate::vpclip_cmd::mview_shaped(ed, layout, k == "Polygonal"),
        Answer::Enter => return Err(Cancelled),
    };
    let b = ed.get_corner(a, key!("Specify opposite corner"))?;
    let (width, height) = ((b.x - a.x).abs(), (b.y - a.y).abs());
    if width < 1e-6 || height < 1e-6 {
        ed.say(key!("The viewport needs some size."));
        return Ok(());
    }
    let center = Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
    edit_layouts(ed, "MVIEW", move |doc| {
        doc.layout(layout).ok_or(key!("The layout is gone."))?;
        let viewport = Viewport::framing(center, width, height, doc.model_bounds());
        Ok(Edit {
            new_viewports: vec![(layout, viewport)],
            ..Edit::default()
        })
    })
}

/// VPSCALE: set a viewport's scale from a ratio such as 1:50, keeping the
/// model point at its middle.
pub fn vpscale(ed: &mut Editor, layout: LayoutId, viewport: ViewportId) -> Result<(), Cancelled> {
    let state = ed.read(move |doc| {
        let vp = doc.viewport_on(layout, viewport)?;
        Some((vp.scale, vp.locked))
    })?;
    let Some((scale, locked)) = state else {
        return Ok(());
    };
    if locked {
        ed.say(key!("The viewport is locked; unlock it with VPLOCK."));
        return Ok(());
    }
    let text = ed.ask_string(
        Options::<String>::new(key!("Enter scale as paper:model, for example 1:50"))
            .default(format_scale(scale)),
    )?;
    let text = match text {
        Answer::Value(text) => text,
        Answer::Enter => format_scale(scale),
        Answer::Keyword(_) => return Err(Cancelled),
    };
    let Some(new_scale) = parse_scale(&text) else {
        ed.say(Wording::new(
            key!("\"%{text}\" is not a scale."),
            &[("text", text.trim())],
        ));
        return Ok(());
    };
    edit_layouts(ed, "VPSCALE", move |doc| {
        with_viewport(doc, viewport, |v| v.scale = new_scale)
            .map(|e| Edit::viewports(vec![(viewport, e)]))
            .ok_or_else(|| key!("The viewport is gone.").to_owned())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::AppState;
    use loricad_canvas::Space;
    use loricad_core::Entity;

    fn new_layout_state() -> (AppState, LayoutId) {
        let mut state = AppState::new();
        state.add_entity(Entity::Line {
            start: Point::new(0.0, 0.0),
            end: Point::new(1000.0, 500.0),
        });
        state.new_layout();
        let Space::Paper(id) = state.space() else {
            panic!("new layout is entered");
        };
        (state, id)
    }

    fn layouts(state: &AppState) -> &[Layout] {
        state.session().document().layouts()
    }

    /// The first sheet's viewports, bottom first.
    fn viewports(state: &AppState) -> Vec<Viewport> {
        let doc = state.session().document();
        (doc.viewports(doc.layouts()[0].id).into_iter())
            .map(|(_, v)| v.clone())
            .collect()
    }

    #[test]
    fn mview_adds_a_viewport_in_one_undo_step() {
        let (mut state, id) = new_layout_state();
        state.start_command("MVIEW", move |ed| mview(ed, id));
        state.settle_command();
        state.answer_point(Point::new(20.0, 20.0));
        state.answer_point(Point::new(100.0, 80.0));
        state.settle_command();
        let all = viewports(&state);
        assert_eq!(all.len(), 2);
        let made = &all[1];
        assert_eq!(
            (made.center, made.width, made.height),
            (Point::new(60.0, 50.0), 80.0, 60.0)
        );
        state.undo();
        assert_eq!(viewports(&state).len(), 1);
    }

    #[test]
    fn vpscale_sets_the_scale_and_keeps_the_view_centre() {
        let (mut state, id) = new_layout_state();
        state.mspace();
        let (layout, viewport) = state.target_viewport().unwrap();
        let before = viewports(&state)[0].clone();
        state.start_command("VPSCALE", move |ed| vpscale(ed, layout, viewport));
        state.settle_command();
        assert!(state.answer_typed("1:100"));
        state.settle_command();
        let after = viewports(&state)[0].clone();
        assert!((after.scale - 0.01).abs() < 1e-12);
        assert_eq!(after.view_center, before.view_center);
        assert_eq!(layouts(&state)[0].id, id);
    }

    #[test]
    fn vpscale_refuses_a_locked_viewport_and_a_bad_scale() {
        let (mut state, _) = new_layout_state();
        state.mspace();
        let (layout, viewport) = state.target_viewport().unwrap();
        let scale = viewports(&state)[0].scale;
        state.start_command("VPSCALE", move |ed| vpscale(ed, layout, viewport));
        state.settle_command();
        assert!(state.answer_typed("fast"));
        state.settle_command();
        assert_eq!(viewports(&state)[0].scale, scale);
        state.toggle_viewport_lock();
        state.start_command("VPSCALE", move |ed| vpscale(ed, layout, viewport));
        state.settle_command();
        assert!(!state.command_running(), "it ended without asking");
    }

    /// A drawing with a line on layer "Walls", and a layout with two viewports.
    fn two_viewport_state() -> (AppState, LayoutId) {
        let (mut state, id) = new_layout_state();
        state.enter_model();
        let walls = state.new_layer();
        state.rename_layer(walls, "Walls");
        state.set_current_layer(walls);
        state.add_entity(Entity::Line {
            start: Point::new(1.0, 1.0),
            end: Point::new(2.0, 2.0),
        });
        state.enter_layout(id);
        let second = viewports(&state)[0].clone();
        let session = &mut state.docs[state.active].session;
        let _ = session.transaction("test", |tx| {
            add_viewport(tx, "test", id, second);
            Ok::<(), ()>(())
        });
        (state, id)
    }

    #[test]
    fn vplayer_freezes_a_layer_in_one_viewport_only_and_undoes() {
        let (mut state, id) = two_viewport_state();
        state.mspace();
        let (_, current) = state.target_viewport().unwrap();
        state.start_command("VPLAYER", move |ed| vplayer(ed, id, Some(current)));
        state.settle_command();
        state.answer_keyword("Freeze");
        state.settle_command();
        assert!(state.answer_typed("walls"));
        state.settle_command();
        state.answer_keyword("Current");
        state.settle_command();
        let walls = state.session().document().layers()[1].id;
        let frozen: Vec<_> = viewports(&state)
            .iter()
            .map(|v| v.is_frozen(walls))
            .collect();
        assert_eq!(frozen.iter().filter(|f| **f).count(), 1, "{frozen:?}");
        let doc = state.session().document();
        assert!(doc.viewport(current).unwrap().is_frozen(walls));

        state.docs[state.active].keep_space_valid();
        let document = &state.session().document();
        // The layer 0 line stays; the Walls line is hidden in this viewport.
        assert_eq!(document.visible_objects().count(), 1, "Walls hidden here");
        assert_eq!(document.selectable_objects().count(), 1);
        assert_eq!(document.visible_in(None).count(), 2, "model space has both");
        state.undo();
        state.docs[state.active].keep_space_valid();
        assert_eq!(state.session().document().visible_objects().count(), 2);
    }

    #[test]
    fn vplayer_all_thaw_reset_and_unknown_layers() {
        let (mut state, id) = two_viewport_state();
        let run = |state: &mut AppState, answers: &[(&str, &str)]| {
            state.start_command("VPLAYER", move |ed| vplayer(ed, id, None));
            state.settle_command();
            for (kind, answer) in answers {
                if *kind == "k" {
                    state.answer_keyword(answer);
                } else {
                    assert!(state.answer_typed(answer));
                }
                state.settle_command();
            }
        };
        run(&mut state, &[("k", "Freeze"), ("t", "Walls, 0")]);
        let counts =
            |s: &AppState| -> Vec<usize> { viewports(s).iter().map(|v| v.frozen.len()).collect() };
        assert_eq!(counts(&state), [2, 2], "no viewport picked: all of them");
        run(&mut state, &[("k", "Thaw"), ("t", "walls")]);
        assert_eq!(counts(&state), [1, 1]);
        run(&mut state, &[("k", "Freeze"), ("t", "Nope")]);
        assert_eq!(counts(&state), [1, 1], "an unknown layer changes nothing");
        run(&mut state, &[("k", "Reset")]);
        assert_eq!(counts(&state), [0, 0]);
    }

    #[test]
    fn layout_new_rename_copy_and_delete_by_name() {
        let (mut state, id) = new_layout_state();
        let run = |state: &mut AppState, option: &str, answers: &[&str]| {
            state.start_command("LAYOUT", move |ed| layout_command(ed, Some(id)));
            state.settle_command();
            state.answer_keyword(option);
            for answer in answers {
                state.settle_command();
                assert!(state.answer_typed(answer));
            }
            state.settle_command();
        };
        run(&mut state, "New", &["Plan"]);
        run(&mut state, "Rename", &["Plan", "Elevation"]);
        run(&mut state, "Copy", &["elevation", "Section"]);
        let names = |s: &AppState| {
            layouts(s)
                .iter()
                .map(|l| l.name.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(names(&state), ["Layout1", "Elevation", "Section"]);
        run(&mut state, "Rename", &["Section", "layout1"]);
        assert_eq!(
            names(&state),
            ["Layout1", "Elevation", "Section"],
            "name taken"
        );
        run(&mut state, "Delete", &["Elevation"]);
        assert_eq!(names(&state), ["Layout1", "Section"]);
        assert_eq!(state.session().document().validate(), Ok(()));
    }
}
