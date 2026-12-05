//! A small preview of a picture for the image dialogs: the file is read and
//! shrunk on a thread of its own, and the preview can be shown at a
//! brightness and contrast without reading the file again.

use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver};

use eframe::egui;
use rust_i18n::t;

/// The longest side of the preview, in pixels.
const SIDE: u32 = 256;

type Pixels = ([usize; 2], Vec<u8>);

#[derive(Default)]
pub(super) struct Preview {
    /// The shrunk picture's straight-alpha RGBA, as read.
    pixels: Option<Pixels>,
    texture: Option<egui::TextureHandle>,
    /// The levels the texture was made at.
    made_at: (u8, u8),
    loading: Option<Receiver<Result<Pixels, String>>>,
}

impl Preview {
    /// Start reading `file`, forgetting any earlier picture.
    pub(super) fn start(&mut self, ctx: &egui::Context, file: PathBuf) {
        self.clear();
        let (send, receive) = channel();
        let ctx = ctx.clone();
        let spawned = std::thread::Builder::new()
            .name("loricad-image-preview".into())
            .spawn(move || {
                let read = loricad_raster::decode(&file)
                    .map_err(|why| why.to_string())
                    .map(|bitmap| {
                        let small = bitmap.downsampled(SIDE);
                        let size = [small.width() as usize, small.height() as usize];
                        (size, small.rgba().to_vec())
                    });
                let _ = send.send(read);
                ctx.request_repaint();
            });
        if spawned.is_ok() {
            self.loading = Some(receive);
        }
    }

    /// Forget the picture.
    pub(super) fn clear(&mut self) {
        *self = Self::default();
    }

    /// Take the picture once it has been read, and make the texture for
    /// `brightness` and `contrast` when it is new or they changed.
    pub(super) fn update(&mut self, ctx: &egui::Context, brightness: u8, contrast: u8) {
        if let Some(loading) = &self.loading {
            if let Ok(done) = loading.try_recv() {
                self.loading = None;
                self.pixels = done.ok();
                self.texture = None;
            }
        }
        let Some((size, rgba)) = &self.pixels else {
            return;
        };
        if self.texture.is_some() && self.made_at == (brightness, contrast) {
            return;
        }
        let mut shown = rgba.clone();
        loricad_raster::adjust_rgba(&mut shown, brightness, contrast);
        let image = egui::ColorImage::from_rgba_unmultiplied(*size, &shown);
        self.texture = Some(ctx.load_texture("image-dialog-preview", image, Default::default()));
        self.made_at = (brightness, contrast);
    }

    pub(super) fn loading(&self) -> bool {
        self.loading.is_some()
    }

    /// Draw the picture shrunk to fit `room`; `expected` says a picture is
    /// expected (so "No preview" is said when it is not coming).
    pub(super) fn paint(&self, ui: &mut egui::Ui, room: egui::Vec2, expected: bool, fade: u8) {
        let (rect, _) = ui.allocate_exact_size(room, egui::Sense::hover());
        match &self.texture {
            Some(texture) => {
                let size = texture.resolution_vec2();
                let fit = (room.x / size.x).min(room.y / size.y).min(1.0);
                let shown = egui::Rect::from_center_size(rect.center(), size * fit);
                let whole = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                // Fade lets the background through, as in the drawing.
                let kept = 1.0 - f32::from(fade.min(100)) / 100.0;
                let tint = egui::Color32::from_white_alpha((kept * 255.0).round() as u8);
                ui.painter().image(texture.id(), shown, whole, tint);
            }
            None if self.loading() => {
                ui.put(rect, egui::Spinner::new());
            }
            None if expected => {
                ui.put(rect, egui::Label::new(t!("No preview")));
            }
            None => {}
        }
    }
}
