//! Showing the scale zones of the layouts' viewports in the Model tab: the
//! status bar's toggle and the system variable `SCALEZONES` (ours, not
//! AutoCAD's). The zones are `Document::scale_zones`.

use loricad_commands::{Command, SysVar, Value};
use loricad_ui::key;

use crate::state::AppState;

pub fn commands() -> Vec<Command<AppState>> {
    vec![Command::new(
        "view.scale_zones",
        key!("Scale Zones"),
        |s: &mut AppState| {
            s.settings.show_scale_zones = !s.settings.show_scale_zones;
        },
    )
    .checked(|s| s.settings.show_scale_zones)
    .transparent()]
}

pub fn variables() -> Vec<SysVar<AppState>> {
    vec![SysVar::int(
        "SCALEZONES",
        key!("Scale zones of the layouts' viewports in the Model tab: 0 hidden, 1 shown"),
        (0, 1),
        |s: &AppState| Value::Int(i64::from(s.settings.show_scale_zones)),
        |s, v| {
            s.settings.show_scale_zones = v == Value::Int(1);
            Ok(())
        },
    )]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scalezones_and_the_button_are_one_setting() {
        let (table, mut state) = (crate::sysvars::table(), AppState::new());
        assert_eq!(table.get("SCALEZONES", &state), Ok(Value::Int(0)));
        let registry = crate::commands::build_registry();
        registry.execute("view.scale_zones", &mut state).unwrap();
        assert_eq!(table.get("SCALEZONES", &state), Ok(Value::Int(1)));
        table.set("scalezones", "0", &mut state).unwrap();
        assert!(!registry.is_checked("view.scale_zones", &state));
    }
}
