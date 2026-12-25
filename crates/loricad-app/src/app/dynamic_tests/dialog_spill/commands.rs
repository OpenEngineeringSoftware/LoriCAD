//! The dialogs the commands open.

use super::*;

#[test]
fn units_keeps_to_its_width() {
    let mut app = app();
    run_command(&mut app, "UNITS");
    keeps_to_its_width(&mut app, "Drawing Units");
}

#[test]
fn point_style_keeps_to_its_width() {
    let mut app = app();
    run_command(&mut app, "DDPTYPE");
    keeps_to_its_width(&mut app, "Point Style");
}

#[test]
fn drawing_properties_keeps_to_its_width() {
    let mut app = app();
    run_command(&mut app, "DWGPROPS");
    keeps_to_its_width(&mut app, "Drawing Properties");
}

#[test]
fn power_select_keeps_to_its_width() {
    let mut app = app();
    run_command(&mut app, "POWERSELECT");
    keeps_to_its_width(&mut app, "Power Select");
}

#[test]
fn find_and_replace_keeps_to_its_width() {
    let mut app = app();
    run_command(&mut app, "FIND");
    keeps_to_its_width(&mut app, "Find and Replace");
}

#[test]
fn overkill_keeps_to_its_width() {
    let mut app = app();
    app.state.add_entity(loricad_core::Entity::Line {
        start: loricad_core::Point::new(0.0, 0.0),
        end: loricad_core::Point::new(10.0, 0.0),
    });
    app.state.select_all();
    run_command(&mut app, "OVERKILL");
    keeps_to_its_width(&mut app, "Delete Duplicate Objects");
}

#[test]
fn purge_keeps_to_its_width() {
    let mut app = app();
    run_command(&mut app, "PURGE");
    keeps_to_its_width(&mut app, "Purge");
}

#[test]
fn page_setup_keeps_to_its_width() {
    let mut app = app();
    run_command(&mut app, "PAGESETUP");
    keeps_to_its_width(&mut app, "Page Setup");
}

#[test]
fn plot_keeps_to_its_width() {
    let mut app = app();
    run_command(&mut app, "PLOT");
    keeps_to_its_width(&mut app, "Plot");
}

#[test]
fn a_long_table_name_and_its_remarks_keep_plot_and_page_setup_to_their_width() {
    let long = "Charte graphique du bureau, traits fins et gris, version de decembre.ctb";
    for title in ["Plot", "Page Setup"] {
        let mut app = app();
        run_command(&mut app, &title.replace(' ', "").to_uppercase());
        let dialogs = &mut app.state.command_dialogs;
        dialogs.plot_tables.problem = Some(loricad_commands::Wording::new(
            "LoriCAD's folder already has another table called %{name}.",
            &[("name", long)],
        ));
        let plot = dialogs.plot.as_mut().map(|d| &mut d.draft);
        let draft = plot.or(dialogs.page_setup.as_mut()).unwrap();
        crate::plot_controls::tables::choose(draft, long);
        keeps_to_its_width(&mut app, title);
    }
}

#[test]
fn field_keeps_to_its_width() {
    let mut app = app();
    run_command(&mut app, "FIELD");
    keeps_to_its_width(&mut app, "Field");
}

#[test]
fn attach_image_keeps_to_its_width() {
    let script = Script::default();
    script.will_open_file(Some(std::path::PathBuf::from("C:/pictures/Site.png")));
    let mut app = app();
    app.state.picker = Box::new(ScriptedPicker(script));
    run_command(&mut app, "IMAGEATTACH");
    keeps_to_its_width(&mut app, "Attach Image");
}

#[test]
fn image_manager_keeps_to_its_width() {
    let mut app = app();
    run_command(&mut app, "IMAGE");
    keeps_to_its_width(&mut app, "Image Manager");
}

#[test]
fn insert_table_keeps_to_its_width() {
    let mut app = app();
    run_command(&mut app, "TABLE");
    keeps_to_its_width(&mut app, "Insert Table");
}

#[test]
fn table_style_manager_keeps_to_its_width() {
    let mut app = app();
    run_command(&mut app, "TABLESTYLE");
    keeps_to_its_width(&mut app, "Table Style Manager");
}

#[test]
fn table_style_form_keeps_to_its_width() {
    let mut app = app();
    app.open_table_style_form();
    keeps_to_its_width(&mut app, "Table Style Manager");
}

#[test]
fn layer_states_manager_keeps_to_its_width() {
    let mut app = app();
    run_command(&mut app, "LAYERSTATE");
    keeps_to_its_width(&mut app, "Layer States Manager");
}

#[test]
fn layer_states_form_keeps_to_its_width() {
    let mut app = app();
    app.open_layer_state_form();
    keeps_to_its_width(&mut app, "Layer States Manager");
}

#[test]
fn attribute_definition_keeps_to_its_width() {
    let mut app = app();
    run_command(&mut app, "ATTDEF");
    keeps_to_its_width(&mut app, "Attribute Definition");
}

#[test]
fn image_manager_path_row_keeps_to_its_width() {
    let mut app = app();
    app.open_image_path_row();
    keeps_to_its_width(&mut app, "Image Manager");
}
