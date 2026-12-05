use loricad_commands::Command;

use crate::state::AppState;

use super::{group, group_edit, group_manager, named_group, ungroup};

pub(crate) fn commands() -> Vec<Command<AppState>> {
    vec![
        Command::new("group.group", "Group", |s: &mut AppState| {
            s.start_command("GROUP", group)
        })
        .checked(|s| s.is_running("GROUP"))
        .transparent(),
        Command::new("group.named", "Named Group", |s: &mut AppState| {
            s.start_command("-GROUP", named_group)
        })
        .checked(|s| s.is_running("-GROUP"))
        .transparent(),
        Command::new("group.ungroup", "Ungroup", |s: &mut AppState| {
            s.start_command("UNGROUP", ungroup)
        })
        .checked(|s| s.is_running("UNGROUP"))
        .transparent(),
        Command::new("group.edit", "Group Edit", |s: &mut AppState| {
            s.start_command("GROUPEDIT", group_edit)
        })
        .checked(|s| s.is_running("GROUPEDIT"))
        .transparent(),
        Command::new("group.manager", "Group Manager", |s: &mut AppState| {
            s.start_command("GROUPMANAGER", group_manager)
        })
        .checked(|s| s.is_running("GROUPMANAGER"))
        .transparent(),
        Command::new(
            "group.selection",
            "Group Selection On/Off",
            |s: &mut AppState| {
                s.settings.select_groups = !s.settings.select_groups;
            },
        )
        .checked(|s| s.settings.select_groups)
        .key("Ctrl+H"),
        Command::new(
            "group.bounding_box",
            "Group Bounding Box",
            |s: &mut AppState| {
                s.settings.show_group_frames = !s.settings.show_group_frames;
            },
        )
        .checked(|s| s.settings.show_group_frames)
        .transparent(),
    ]
}
