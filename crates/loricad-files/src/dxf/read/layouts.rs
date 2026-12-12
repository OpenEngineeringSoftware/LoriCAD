//! Layouts and viewports in a DXF being read.
//!
//! R2000 and later name their layouts in `LAYOUT` objects, each tied to a
//! block record (`*Paper_Space`, `*Paper_Space0`...) that owns its entities,
//! which are either in `ENTITIES` with group 67 = 1 (owned by 330) or inside
//! the block. `Spaces::scan` reads the layouts first; the main loop then asks
//! `space_of` where each entity goes, and `finish` shifts sheet coordinates
//! (a layout's origin is its printable area) and stores the layouts.
//! Older files have one unnamed paper space: it becomes "Layout1".

use std::collections::HashMap;

use loricad_core::{Document, Entity, EntityId, Layout, LayoutId, Point, Viewport, MIN_SHEET};

use super::{decode, Importer, Record};

mod plot_settings;

/// Where an entity belongs.
pub(super) enum Space {
    Model,
    Sheet(LayoutId),
    /// A paper space entity with no layout to put it on.
    Skip,
}

impl Space {
    pub(super) fn layout(&self) -> Option<LayoutId> {
        match self {
            Space::Sheet(id) => Some(*id),
            _ => None,
        }
    }
}

/// A4 landscape, for a layout whose size the file does not give.
const DEFAULT_SHEET: (f64, f64) = (297.0, 210.0);

#[derive(Default)]
pub(super) struct Spaces {
    layouts: Vec<Layout>,
    by_record: HashMap<String, LayoutId>,
    by_block: HashMap<String, LayoutId>,
    by_name: HashMap<String, LayoutId>,
    /// The layout of `*Paper_Space`, where entities with no owner go.
    first: Option<LayoutId>,
    /// Layer names by the handle of their table record (for frozen layers).
    layer_names: HashMap<String, String>,
    /// Frozen layer names to resolve once every layer is known, by viewport
    /// (`None`: the sheet-wide viewport, so the layout's paper space).
    frozen: Vec<(LayoutId, Option<EntityId>, Vec<String>)>,
    unsupported_views: usize,
    /// The outline object's handle of each clipped viewport, by layout and
    /// viewport, resolved once every entity is read.
    clips: Vec<(LayoutId, EntityId, String)>,
    /// Clipped viewports whose outline could not be used.
    clipped: usize,
    unsupported_plot_settings: usize,
    /// Viewports whose own coordinate system was 3D or mirrored.
    tilted_ccs: usize,
}

/// What a `LAYOUT` object says before the layouts are built.
struct Raw {
    name: String,
    tab: i64,
    record: String,
    size: Option<(f64, f64)>,
    plot: plot_settings::Parsed,
}

fn raw_layout(record: &Record) -> Raw {
    let mut raw = Raw {
        name: String::new(),
        tab: 0,
        record: String::new(),
        size: None,
        plot: plot_settings::parse(record),
    };
    let mut sub = String::new();
    let (mut paper, mut limits) = ([None; 2], [None; 4]);
    for group in &record.groups {
        let number = group.value.parse::<f64>().ok().filter(|v| v.is_finite());
        match (sub.as_str(), group.code) {
            (_, 100) => sub.clone_from(&group.value),
            ("AcDbPlotSettings", 44) => paper[0] = number,
            ("AcDbPlotSettings", 45) => paper[1] = number,
            ("AcDbLayout", 1) => raw.name = decode(&group.value),
            ("AcDbLayout", 71) => raw.tab = group.value.parse().unwrap_or(0),
            ("AcDbLayout", 330) => raw.record = group.value.to_uppercase(),
            ("AcDbLayout", 10) => limits[0] = number,
            ("AcDbLayout", 20) => limits[1] = number,
            ("AcDbLayout", 11) => limits[2] = number,
            ("AcDbLayout", 21) => limits[3] = number,
            _ => {}
        }
    }
    // The paper size in millimetres, else the size of the layout's limits.
    let fits = |w: f64, h: f64| w >= MIN_SHEET && h >= MIN_SHEET;
    raw.size = match (paper, limits) {
        ([Some(w), Some(h)], _) if fits(w, h) => Some((w, h)),
        (_, [Some(x0), Some(y0), Some(x1), Some(y1)]) if fits(x1 - x0, y1 - y0) => {
            Some((x1 - x0, y1 - y0))
        }
        _ => None,
    };
    raw
}

impl Spaces {
    /// Read the layouts of a file (and make an implicit one for old files whose
    /// paper space holds entities).
    pub(super) fn scan(records: &[Record], document: &mut Document) -> Self {
        let mut spaces = Spaces::default();
        let (mut section, mut table) = (String::new(), String::new());
        let mut block_names: HashMap<String, String> = HashMap::new();
        let mut raws = Vec::new();
        let (mut layout_objects, mut paper_entities) = (0, 0);
        for record in records {
            match record.name.as_str() {
                "SECTION" => section = record.text(2).unwrap_or("").to_owned(),
                "ENDSEC" => section.clear(),
                "TABLE" => table = record.text(2).unwrap_or("").to_owned(),
                "ENDTAB" => table.clear(),
                "BLOCK_RECORD" if table == "BLOCK_RECORD" => {
                    if let (Some(handle), Some(name)) = (record.text(5), record.text(2)) {
                        block_names.insert(handle.to_uppercase(), name.to_lowercase());
                    }
                }
                "LAYER" if table == "LAYER" => {
                    if let (Some(handle), Some(name)) = (record.text(5), record.text(2)) {
                        spaces
                            .layer_names
                            .insert(handle.to_uppercase(), decode(name));
                    }
                }
                "LAYOUT" if section == "OBJECTS" => {
                    layout_objects += 1;
                    raws.push(raw_layout(record));
                }
                _ if section == "ENTITIES" && record.int(67) == Some(1) => paper_entities += 1,
                _ => {}
            }
        }
        let is_model = |r: &Raw| {
            block_names
                .get(&r.record)
                .is_some_and(|b| b == "*model_space")
                || r.name.eq_ignore_ascii_case("model")
        };
        // The Model layout is not a sheet, but its plot settings are the
        // Model tab's.
        if let Some(at) = raws.iter().position(&is_model) {
            let model = raws.remove(at);
            let (width, height) = model.size.unwrap_or(DEFAULT_SHEET);
            let (plot, unsupported) = model.plot.finish(width, height);
            spaces.unsupported_plot_settings += usize::from(unsupported);
            if plot.is_valid() {
                document.set_model_plot(plot);
            }
        }
        raws.retain(|r| !is_model(r));
        raws.sort_by_key(|r| r.tab);
        if layout_objects == 0 && paper_entities > 0 {
            raws.push(Raw {
                name: "Layout1".into(),
                tab: 1,
                record: String::new(),
                size: None,
                plot: Default::default(),
            });
        }
        for raw in raws {
            let id = document.allocate_layout_id();
            let mut name = if raw.name.trim().is_empty() {
                format!("Layout{}", spaces.layouts.len() + 1)
            } else {
                raw.name.clone()
            };
            while spaces.by_name.contains_key(&name.to_lowercase()) {
                name.push_str(" (2)");
            }
            let (width, height) = raw.size.unwrap_or(DEFAULT_SHEET);
            let (plot, unsupported) = raw.plot.finish(width, height);
            spaces.unsupported_plot_settings += usize::from(unsupported);
            spaces.by_name.insert(name.to_lowercase(), id);
            if let Some(block) = block_names.get(&raw.record) {
                spaces.by_block.insert(block.clone(), id);
            }
            spaces.by_record.insert(raw.record.clone(), id);
            if spaces.first.is_none()
                || block_names
                    .get(&raw.record)
                    .is_some_and(|b| b == "*paper_space")
            {
                spaces.first = Some(id);
            }
            spaces.layouts.push(Layout {
                id,
                name,
                width,
                height,
                plot,
                paper_frozen: Vec::new(),
            });
        }
        spaces
    }

    /// Whether a block holds a sheet's entities, so the main loop reads it.
    pub(super) fn is_sheet_block(&self, block: &str) -> bool {
        self.by_block.contains_key(&block.to_lowercase())
    }

    /// Where an entity goes: model space, a layout's sheet, or nowhere.
    pub(super) fn space_of(&self, record: &Record, block: &str) -> Space {
        if !block.is_empty() {
            return self
                .by_block
                .get(&block.to_lowercase())
                .map_or(Space::Skip, |id| Space::Sheet(*id));
        }
        if record.int(67) != Some(1) {
            return Space::Model;
        }
        let owner = record
            .owner()
            .and_then(|h| self.by_record.get(&h.to_uppercase()));
        let named = record
            .text(410)
            .and_then(|n| self.by_name.get(&decode(n).to_lowercase()));
        owner
            .or(named)
            .or(self.first.as_ref())
            .map_or(Space::Skip, |id| Space::Sheet(*id))
    }

    /// Add a `VIEWPORT` entity to its layout's sheet, with its layer, colour
    /// and linetype. The sheet-wide viewport (id 1) is not a window: only its
    /// frozen layers are kept, as the paper space's. Views that are not plan
    /// views cannot be shown.
    pub(super) fn viewport(&mut self, record: &Record, layout: LayoutId, importer: &mut Importer) {
        let frozen: Vec<String> = record
            .groups
            .iter()
            .filter(|g| g.code == 331)
            .filter_map(|g| self.layer_names.get(&g.value.to_uppercase()).cloned())
            .collect();
        if record.int(69) == Some(1) {
            if !frozen.is_empty() {
                self.frozen.push((layout, None, frozen));
            }
            return;
        }
        let number = |code, default| record.number(code).unwrap_or(default);
        let flags = record.int(90).unwrap_or(0);
        let looks_down =
            number(16, 0.0).abs() < 1e-9 && number(26, 0.0).abs() < 1e-9 && number(36, 1.0) > 0.0;
        // The view twist (51), in degrees counter-clockwise.
        let twist = number(51, 0.0)
            .to_radians()
            .rem_euclid(std::f64::consts::TAU);
        let view_height = number(45, 0.0);
        let (width, height) = (number(40, 0.0), number(41, 0.0));
        if !looks_down || flags & 1 != 0 || view_height <= 0.0 || width <= 0.0 || height <= 0.0 {
            self.unsupported_views += 1;
            return;
        }
        // A non-rectangular viewport names its outline object (340).
        let clip = (flags & 0x1_0000 != 0).then(|| record.text(340).unwrap_or("").to_uppercase());
        let viewport = Viewport {
            center: Point::new(number(10, 0.0), number(20, 0.0)),
            width,
            height,
            // The view centre is relative to the target, in the view's own
            // axes, which the twist turns.
            view_center: {
                let (s, c) = (-twist).sin_cos();
                let (x, y) = (number(12, 0.0), number(22, 0.0));
                Point::new(
                    number(17, 0.0) + x * c - y * s,
                    number(27, 0.0) + x * s + y * c,
                )
            },
            scale: height / view_height,
            locked: flags & 0x4000 != 0,
            on: record.int(68).unwrap_or(1) != 0,
            frozen: Vec::new(),
            // The viewport's own coordinate system (AutoCAD's per-viewport UCS).
            ccs: match super::ucs::axes(record, 110) {
                Some(Some(ccs)) => ccs,
                Some(None) => {
                    self.tilted_ccs += 1;
                    loricad_core::Ccs::WORLD
                }
                None => loricad_core::Ccs::WORLD,
            },
            twist,
            clip: None,
        };
        let count = importer.document.objects().len();
        importer.add(record, Entity::Viewport(Box::new(viewport)));
        let added = importer.document.objects();
        let Some(id) = added.last().filter(|_| added.len() > count).map(|o| o.id) else {
            return;
        };
        self.frozen.push((layout, Some(id), frozen));
        if let Some(handle) = clip {
            self.clips.push((layout, id, handle));
        }
    }

    /// Resolve frozen layers and outlines, and store the layouts. A sheet's
    /// coordinates are kept as they are: as in AutoCAD, its origin is the
    /// printable corner. Returns what could not be read faithfully.
    pub(super) fn finish(mut self, importer: &mut Importer) -> Vec<String> {
        for (layout, viewport, names) in std::mem::take(&mut self.frozen) {
            let layers: Vec<_> = names.iter().map(|n| importer.layer_named(n)).collect();
            match viewport {
                None => {
                    if let Some(sheet) = self.layouts.iter_mut().find(|l| l.id == layout) {
                        sheet.set_paper_frozen(&layers, true);
                    }
                }
                Some(id) if !layers.is_empty() => {
                    change_viewport(importer, id, |vp| vp.set_frozen(&layers, true));
                }
                Some(_) => {}
            }
        }
        for (layout, viewport, handle) in std::mem::take(&mut self.clips) {
            let found = importer.handles.get(&handle).copied();
            let usable = found.filter(|id| {
                importer.document.object(*id).is_some_and(|o| {
                    o.layout == Some(layout)
                        && loricad_core::layout::clip::closed_outline(&o.entity, 0.01).is_some()
                })
            });
            match usable {
                Some(outline) => change_viewport(importer, viewport, |vp| vp.clip = Some(outline)),
                None => self.clipped += 1,
            }
        }
        let warnings = self.warnings();
        let document = &mut importer.document;
        document.set_layouts(self.layouts);
        document.set_active_layout(None);
        warnings
    }

    fn warnings(&self) -> Vec<String> {
        let mut warnings: Vec<String> = crate::dxf::ccs::warning(self.tilted_ccs)
            .into_iter()
            .collect();
        if self.unsupported_views > 0 {
            warnings.push(format!(
                "Skipped {} that show a perspective or 3D view.",
                loricad_core::plural(self.unsupported_views, "viewport")
            ));
        }
        if self.clipped > 0 {
            warnings.push(format!(
                "{} with a non-rectangular outline came in as rectangles.",
                loricad_core::plural(self.clipped, "viewport")
            ));
        }
        if self.unsupported_plot_settings > 0 {
            warnings.push(format!(
                "{} layout{} had unsupported or damaged plot settings; safe defaults were used.",
                self.unsupported_plot_settings,
                if self.unsupported_plot_settings == 1 {
                    ""
                } else {
                    "s"
                }
            ));
        }
        warnings
    }
}

/// Change the viewport object `id` that was read.
fn change_viewport(importer: &mut Importer, id: EntityId, change: impl FnOnce(&mut Viewport)) {
    if let Some(vp) = importer.document.viewport(id) {
        let mut vp = vp.clone();
        change(&mut vp);
        importer
            .document
            .replace(id, Entity::Viewport(Box::new(vp)));
    }
}
