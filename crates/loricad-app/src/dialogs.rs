//! Which dialogs are open.

use loricad_core::block::attribute_draft::{DefinitionDraft, EditorDraft};
use loricad_core::block::block_draft::BlockDraft;
use loricad_core::block::FieldDraft;
use loricad_core::drawing_properties::DrawingProperties;

use crate::state::AppState;

/// The print backend, shared with the threads that talk to it.
#[derive(Clone)]
pub struct PrintHandle(pub std::sync::Arc<dyn crate::print_backend::PrintBackend>);

impl Default for PrintHandle {
    fn default() -> Self {
        Self(std::sync::Arc::from(crate::print_backend::system_backend()))
    }
}

/// What the dialogs a command opens hold while they are open.
#[derive(Default)]
pub struct CommandDialogs {
    /// The file dialog about to open (`picker/ask.rs`).
    pub file_ask: crate::picker::FileAsk,
    /// Where paper plots go; the printers of this machine unless a test says otherwise.
    pub print: PrintHandle,
    pub aliases: Option<crate::app::alias_editor::Editor>,
    /// The Customize Ribbon dialog, and a request to open it (the app makes
    /// it, as it holds the ribbon file's contents).
    pub ribbon_editor: Option<crate::app::ribbon_editor::Editor>,
    pub ribbon_editor_wanted: bool,
    /// The Settings window is open.
    pub settings_open: bool,
    /// The Find and Replace window.
    pub find: crate::find_replace::Find,
    /// The Power Select dialog.
    pub power_select: crate::power_select::Dialog,
    /// The Purge dialog.
    pub purge: crate::app::purge_dialog::Dialog,
    /// The OVERKILL dialog while it is open: the settings as edited.
    pub overkill: Option<loricad_core::overkill::Settings>,
    /// The Linetype Manager is open.
    pub linetypes: bool,
    /// The Text Style dialog is open.
    pub text_styles: bool,
    /// The Dimension Style dialog is open.
    pub dim_style: bool,
    /// The Dimension Style Manager is open.
    pub dim_manager: bool,
    /// What the Modify Dimension Style dialog edits.
    pub dim_edit: crate::dim_style_table::DimEdit,
    /// Which multileader-style dialogs are open.
    pub mleader: crate::mleader_style_table::Dialogs,
    /// The Page Setup dialog's working copy while it is open.
    pub page_setup: Option<crate::layouts::PageDraft>,
    /// The Units dialog's working copy, while it is open.
    pub units: Option<loricad_core::Units>,
    /// The Units dialog's direction of angle 0: an axis or the user's own.
    pub units_direction: crate::units_pick::Direction,
    /// The Point Style dialog's working copy, while it is open.
    pub point_style: Option<crate::point_vars::Draft>,
    pub definition: Option<DefinitionDraft>,
    pub editor: Option<EditorDraft>,
    /// The attribute values of a block being inserted (`ATTDIA` 1).
    pub values: Option<crate::attribute_form::Form>,
    pub block: Option<BlockDraft>,
    pub field: Option<FieldDraft>,
    /// The Attach External Reference dialog, while it is open.
    pub xref_attach: Option<loricad_core::XrefAttachDraft>,
    /// The Attach Image dialog, while it is open.
    pub image_attach: Option<crate::app::image_attach_dialog::Attaching>,
    /// The Image Adjust dialog, while it is open.
    pub image_adjust: Option<crate::app::image_adjust_dialog::Adjusting>,
    /// The Insert Table dialog's working copy, while it is open.
    pub table_insert: Option<loricad_core::TableInsertDraft>,
    /// The Check Spelling dialog's correction box, while it is open.
    pub spell: Option<crate::app::spell_dialog::Spelling>,
    /// The Table Style Manager, while it is open.
    pub table_styles: Option<crate::app::table_style_manager::Manager>,
    /// The Layer States Manager, while it is open.
    pub layer_states: Option<crate::app::layer_state_manager::Manager>,
    /// The Image Manager, while it is open.
    pub image_manager: Option<crate::app::image_manager::Manager>,
    /// The Drawing Properties dialog, while it is open.
    pub properties: Option<DrawingProperties>,
    /// The Plot dialog (`PLOT`, `PREVIEW`), while it is open.
    pub plot: Option<crate::plot_job::PlotDialog>,
    /// The plot style tables that dialog and Page Setup offer.
    pub plot_tables: crate::plot_controls::tables::TableList,
    /// How far its preview is zoomed in, and the sharp picture of the part in view.
    pub plot_zoom: crate::plot_zoom::Zoom,
    /// What finished -PLOT commands asked for.
    pub plot_requests: crate::plot_line::PlotRequests,
    /// Plot files written for the Plot dialog with "Open in viewer when done",
    /// for the window to open in the system's viewer.
    pub plots_to_view: Vec<std::path::PathBuf>,
    /// The Content Manager window (it never takes the keyboard: it is modeless).
    pub content: crate::content_manager::Window,
    /// The Blocks palette's state while the program runs (what it keeps
    /// between sessions is in the settings).
    pub blocks: crate::blocks_palette::Palette,
}

impl AppState {
    pub fn open_alias_editor(&mut self) {
        self.command_dialogs.aliases = Some(crate::app::alias_editor::Editor::new(
            &self.settings.command_aliases,
        ));
    }

    pub fn open_ribbon_editor(&mut self) {
        self.command_dialogs.ribbon_editor_wanted = true;
    }

    /// A dialog is open and owns the keyboard.
    pub fn modal_open(&self) -> bool {
        self.command_dialogs.settings_open
            || self.command_dialogs.aliases.is_some()
            || self.command_dialogs.ribbon_editor.is_some()
            || self.command_dialogs.ribbon_editor_wanted
            || !self.opens.large.is_empty()
            || self.read_only_open().is_some()
            || self.export_over().is_some()
            || (self.command_dialogs.units.is_some()
                && self.command_dialogs.units_direction.picking.is_none())
            || self.command_dialogs.properties.is_some()
            || self.command_dialogs.point_style.is_some()
            || self.command_dialogs.power_select.open
            || self.command_dialogs.overkill.is_some()
            || self.command_dialogs.definition.is_some()
            || self.command_dialogs.editor.is_some()
            || self.command_dialogs.values.is_some()
            || self.command_dialogs.block.is_some()
            || self.command_dialogs.field.is_some()
            || self.command_dialogs.xref_attach.is_some()
            || self.command_dialogs.image_attach.is_some()
            || self.command_dialogs.image_adjust.is_some()
            || self.command_dialogs.image_manager.is_some()
            || self.command_dialogs.table_insert.is_some()
            || self.command_dialogs.spell.is_some()
            || self.command_dialogs.table_styles.is_some()
            || self.command_dialogs.layer_states.is_some()
            || (self.command_dialogs.purge.open && !self.command_running())
            || self.command_dialogs.linetypes
            || self.command_dialogs.text_styles
            || self.command_dialogs.dim_style
            || self.command_dialogs.dim_manager
            || self.command_dialogs.mleader.style
            || self.command_dialogs.mleader.manager
            || self.command_dialogs.page_setup.is_some()
            || self
                .command_dialogs
                .plot
                .as_ref()
                .is_some_and(|d| d.picking.is_none())
    }
}
