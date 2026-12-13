//! Some meshes, with the textures they point at so that those outlive the
//! picture cache of small text.

use std::sync::Arc;

use egui::epaint::Mesh;
use egui::TextureHandle;

#[derive(Default)]
pub(crate) struct Piece {
    meshes: Vec<Arc<Mesh>>,
    _textures: Vec<TextureHandle>,
}

impl Piece {
    pub fn new(meshes: Vec<Mesh>, textures: Vec<TextureHandle>) -> Self {
        Self {
            meshes: meshes.into_iter().map(Arc::new).collect(),
            _textures: textures,
        }
    }

    pub fn meshes(&self) -> &[Arc<Mesh>] {
        &self.meshes
    }

    pub fn textures(&self) -> &[TextureHandle] {
        &self._textures
    }
}
