//! Opening the system's file dialogs above LoriCAD's own windows.
//!
//! Dialogs and panels in windows of their own are kept above the main window,
//! and a file dialog opened while they are there comes up behind them. They
//! have to be let down first, which takes two frames. A [`Cleared`] is the
//! proof that it was done, and [`FilePicker::with`] asks for one, so a file
//! dialog that forgets the wait does not compile. There are three ways to get
//! one: [`AppState::ask_file`] for a command or a request handled after the
//! window is drawn (any plain button will do), [`Cleared::button`] for a
//! button whose dialog needs the answer in place, and [`Cleared::wait`] for
//! code that runs every frame.
//!
//! [`FilePicker::with`]: crate::picker::FilePicker::with

use std::path::PathBuf;

use eframe::egui;
use loricad_ui::{widgets, Theme};

use crate::state::AppState;

/// The windows above the main one are let down: a file dialog may open now.
/// Use it in the frame it was given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cleared(());

impl Cleared {
    /// A secondary button that opens a file dialog: given when it is time to
    /// open it, a moment after the click.
    pub fn button(ui: &mut egui::Ui, theme: &Theme, text: &str) -> Option<Self> {
        widgets::file_button(ui, theme, text).then_some(Self(()))
    }

    /// Called on each frame until it answers: `None` while the windows are
    /// being let down. `key` names what is waiting.
    pub fn wait(ctx: &egui::Context, key: &str) -> Option<Self> {
        let key = egui::Id::unique(("file_ask", key));
        widgets::windows_let_down(ctx, key, true).then_some(Self(()))
    }

    #[cfg(test)]
    pub fn for_test() -> Self {
        Self(())
    }
}

type Job = Box<dyn FnOnce(&mut AppState, Cleared)>;

/// The file dialog about to open, if any.
#[derive(Default)]
pub struct FileAsk {
    /// Dialogs and panels are in windows of their own, so a file dialog has
    /// to wait for them.
    waits: bool,
    job: Option<Job>,
    /// A plugin file or folder chosen to be installed.
    pub plugin: Option<PathBuf>,
}

impl FileAsk {
    /// Whether a file dialog is about to open.
    pub fn is_pending(&self) -> bool {
        self.job.is_some()
    }

    /// Told on each frame whether dialogs are in windows of their own.
    pub fn set_waits(&mut self, waits: bool) {
        self.waits = waits;
    }
}

impl AppState {
    /// Run `job`, which opens a file dialog, once the windows that would
    /// cover it are let down. `Some` is its answer when nothing had to be
    /// waited for; `None` when it runs in a moment, so it must do all that
    /// follows from the answer itself. One asked for while another is about
    /// to open (a second click) is dropped.
    pub fn ask_file<T>(
        &mut self,
        job: impl FnOnce(&mut AppState, Cleared) -> T + 'static,
    ) -> Option<T> {
        if !self.command_dialogs.file_ask.waits {
            return Some(job(self, Cleared(())));
        }
        if self.command_dialogs.file_ask.job.is_none() {
            self.command_dialogs.file_ask.job = Some(Box::new(move |state, pass| {
                job(state, pass);
            }));
        }
        None
    }

    /// Open the file dialog that was asked for, when it is time. Called at
    /// the end of each frame.
    pub fn run_file_ask(&mut self, ctx: &egui::Context) {
        if !self.command_dialogs.file_ask.is_pending() {
            return;
        }
        let Some(pass) = Cleared::wait(ctx, "command") else {
            return;
        };
        if let Some(job) = self.command_dialogs.file_ask.job.take() {
            job(self, pass);
        }
        ctx.request_repaint();
    }
}

#[cfg(test)]
#[path = "ask_tests.rs"]
mod tests;
