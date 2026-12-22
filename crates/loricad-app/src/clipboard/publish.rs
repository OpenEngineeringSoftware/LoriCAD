//! Putting a copy on the system clipboard. This program's own form goes
//! first, so a paste works at once. The drawing for AutoCAD takes its console
//! a few seconds: it is made on a thread of its own and added after, because
//! no other command, a paste included, may start while the copy still runs.

use std::sync::Arc;

use loricad_commands::Waker;

use super::{system, Clipboard, ClipboardSlot};
use crate::state::AppState;

impl ClipboardSlot {
    /// Keep `clipboard` for pasting and put it on the system clipboard.
    /// Returns a warning; one about AutoCAD's form comes later, through
    /// [`AppState::report_clipboard`], and calls `wake`.
    pub(super) fn set(&self, clipboard: Clipboard, wake: Option<Arc<Waker>>) -> Option<String> {
        let text = clipboard.to_text().unwrap_or_default();
        // Other programs get the rest: a viewport shows this drawing.
        let bare = clipboard.drawing.without_viewports();
        let shown = bare.unwrap_or_else(|| clipboard.drawing.clone());
        let written = if text.is_empty() {
            Err("The selection could not be serialized for the system clipboard.".into())
        } else {
            system::write_copy(&text, &shown)
        };
        let base = clipboard.base;
        let mut inner = self.inner();
        inner.written.clone_from(&text);
        inner.clipboard = Some(clipboard);
        drop(inner);
        match written {
            Err(why) => return Some(why.to_string()),
            Ok(Some(stamp)) if !shown.objects().is_empty() => {
                self.later(wake, move || {
                    system::add_autocad(&text, &shown, base, stamp)
                        .err()
                        .map(|why| why.to_string())
                });
            }
            Ok(_) => {}
        }
        None
    }

    /// Do slow `work` on a thread of its own and keep what went wrong.
    fn later(
        &self,
        wake: Option<Arc<Waker>>,
        work: impl FnOnce() -> Option<String> + Send + 'static,
    ) {
        let slot = self.clone();
        let started = std::thread::Builder::new()
            .name("clipboard for AutoCAD".into())
            .spawn(move || {
                if let Some(warning) = work() {
                    slot.inner().late = Some(warning);
                    if let Some(wake) = wake {
                        (wake.0)();
                    }
                }
            });
        if let Err(error) = started {
            self.inner().late = Some(format!("AutoCAD clipboard: {error}"));
        }
    }
}

impl AppState {
    /// Say what went wrong after a copy had ended. Called every frame.
    pub fn report_clipboard(&mut self) {
        let late = self.clipboard.inner().late.take();
        if let Some(warning) = late {
            self.tell(warning);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;
    use std::time::Duration;

    use super::*;

    #[test]
    fn slow_work_does_not_hold_the_copy_and_its_warning_comes_later() {
        let mut state = AppState::new();
        let (woken, heard) = channel();
        let (release, held) = channel::<()>();
        let wake = Waker(Box::new(move || {
            let _ = woken.send(());
        }));
        state.clipboard.later(Some(Arc::new(wake)), move || {
            let _ = held.recv_timeout(Duration::from_secs(20));
            Some("AutoCAD clipboard: no".to_owned())
        });
        // Back here while the work is still held.
        assert!(state.clipboard.inner().late.is_none());
        release.send(()).unwrap();
        heard.recv_timeout(Duration::from_secs(20)).unwrap();
        state.report_clipboard();
        assert_eq!(state.message, "AutoCAD clipboard: no");
        assert!(state.clipboard.inner().late.is_none());
    }
}
