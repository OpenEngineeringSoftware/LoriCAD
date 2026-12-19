//! Console programs LoriCAD starts in the background (PowerShell for the
//! printers, `reg`, a plugin's Python) get no window of their own on Windows,
//! where one would otherwise flash on the screen.

use std::process::Command;

#[cfg(windows)]
pub fn no_window(command: &mut Command) -> &mut Command {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NO_WINDOW)
}

#[cfg(not(windows))]
pub fn no_window(command: &mut Command) -> &mut Command {
    command
}
