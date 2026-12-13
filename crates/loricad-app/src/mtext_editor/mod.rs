//! The in-place multiline text editor. `state` is the draft and every
//! operation on it, with no UI; the rest turns keys and clicks into those
//! operations and paints the result over the drawing.

mod app_state;
mod box_handles;
mod field_dialog;
#[cfg(test)]
mod field_pick_tests;
mod history;
mod input;
mod paragraph_dialog;
mod ruler;
mod spelling;
mod state;
mod toolbar;
mod window;
#[cfg(test)]
mod window_tests;

pub use input::Outcome;
pub use spelling::Aids;
pub use state::MTextEditor;
pub use window::show;
