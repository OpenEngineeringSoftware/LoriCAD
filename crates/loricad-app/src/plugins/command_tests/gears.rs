//! The bundled gears plugin, run for real: its folder is a valid package, and GEAR
//! draws what the form and the centre ask for, as one undo step.

use super::*;
use crate::plugins::form::FormAnswer;
use loricad_api::plugin_ops::PanelItem;

/// Wait for the form, set the numbers named in `numbers` and press Draw.
fn fill_and_draw(rig: &mut Rig, numbers: &[(&str, f64)]) {
    let hub = Arc::clone(&rig.state.automation.plugin_hub);
    let mut found = None;
    let limit = Instant::now() + Duration::from_secs(10);
    while found.is_none() && Instant::now() < limit {
        rig.state.pump_command();
        found = hub.open_form();
        std::thread::sleep(Duration::from_millis(5));
    }
    let (port, view) = found.expect("the form did not open");
    assert_eq!(view.buttons, ["Cancel", "Draw"]);
    let mut items = view.items.clone();
    for item in &mut items {
        if let PanelItem::Number { id, value, .. } = item {
            if let Some((_, to)) = numbers.iter().find(|(n, _)| n == id) {
                *value = *to;
            }
        }
    }
    let button = Some(1);
    port.form.answer(view.serial, FormAnswer { button, items });
}

fn run_gear(rig: &mut Rig, numbers: &[(&str, f64)]) {
    rig.type_command("GEAR");
    fill_and_draw(rig, numbers);
    let limit = Instant::now() + Duration::from_secs(30);
    while rig.state.command_running() {
        assert!(Instant::now() < limit, "the command did not end");
        rig.state.pump_command();
        if rig.state.waiting().is_some() {
            rig.state.answer_point(Point::new(0.0, 0.0));
        } else {
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}

#[test]
fn the_gears_plugin_is_valid_and_draws_one_gear_or_a_pair() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins");
    let found = super::super::discover(Some(&folder), None);
    let gears = found.iter().find(|p| p.id == "gears").unwrap();
    assert_eq!(gears.problem(), None);
    let manifest = gears.manifest.as_ref().unwrap();
    assert!(manifest.permissions.write && !manifest.permissions.read);
    assert!(gears.dir.join(&manifest.icon).is_file());
    let script = std::fs::read_to_string(gears.dir.join(&manifest.entry)).unwrap();
    let maths = std::fs::read_to_string(gears.dir.join("gear_math.py")).unwrap();
    let Some(mut rig) = rig(
        "gears",
        "[permissions]
write = true
",
        &script,
    ) else {
        return;
    };
    std::fs::write(rig.root.join("plug/gear_math.py"), maths).unwrap();
    // Module 2, 20 teeth, bore 8 and the pitch circle (the form's defaults).
    run_gear(&mut rig, &[]);
    let drawn = rig.entities();
    assert_eq!(drawn.len(), 3, "{drawn:?}");
    assert!(matches!(&drawn[0], Entity::Polyline { closed: true, .. }));
    assert!(matches!(&drawn[1], Entity::Circle { radius, .. } if (radius - 4.0).abs() < 1e-9));
    assert!(matches!(&drawn[2], Entity::Circle { radius, .. } if (radius - 20.0).abs() < 1e-9));
    // The form remembers the last values, so a second run with a mate adds two gears.
    run_gear(&mut rig, &[("mate_teeth", 30.0)]);
    assert_eq!(rig.entities().len(), 3 + 6);
    rig.state.undo();
    assert_eq!(rig.entities().len(), 3, "the pair was one undo step");
}
