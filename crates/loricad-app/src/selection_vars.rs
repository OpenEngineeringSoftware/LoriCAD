//! Profile preferences for selection gestures at the command line.

use loricad_canvas::PickMode;
use loricad_commands::{SysVar, Value};
use loricad_ui::key;

use crate::state::AppState;

pub fn variables() -> Vec<SysVar<AppState>> {
    let mode = |name| {
        SysVar::int(
            name,
            key!("Selection mode: 0 two clicks, 1 drag, 2 both"),
            (0, 2),
            |s: &AppState| Value::Int(s.settings.selection.mode as i64),
            |s, v| {
                s.settings.selection.mode = match v {
                    Value::Int(0) => PickMode::TwoClicks,
                    Value::Int(2) => PickMode::Both,
                    _ => PickMode::Drag,
                };
                Ok(())
            },
        )
    };
    vec![
        mode("PICKMODE"),
        mode("PICKDRAG"),
        SysVar::int(
            "LASSO",
            key!("Freehand selection while dragging: 0 off, 1 on"),
            (0, 1),
            |s| Value::Int(i64::from(s.settings.selection.lasso)),
            |s, v| {
                s.settings.selection.lasso = matches!(v, Value::Int(1));
                Ok(())
            },
        ),
    ]
}
