//! What HATCH remembers between uses, as AutoCAD's `HPNAME`, `HPANG`,
//! `HPSCALE`, `HPSPACE`, `HPDOUBLE` and `HPISLANDDETECTION`: saved with the
//! user's settings, not in the drawing. The pattern's origin is remembered
//! too (AutoCAD's `HPORIGIN`; it is a point, so it has no variable here).
//! The gradient settings are in `hatch_gradient.rs`.

use loricad_commands::{Kind, SysVar, Value};
use loricad_core::hatch::{
    builtin, HatchEntity, HatchFill, HatchLoop, HatchPattern, HatchStyle, PatternDef, PatternType,
    MAX_NAME,
};
use loricad_core::{Ccs, Point};
use loricad_ui::key;

use crate::content_library::LibraryHandle;
use crate::hatch_gradient::{kind_named, GradientMemory, KINDS};
use crate::state::AppState;

/// The definition of pattern `name` (any case): a built-in one, or one of the
/// library's hatch patterns.
pub fn pattern_def(library: &LibraryHandle, name: &str) -> Option<PatternDef> {
    builtin()
        .find(name)
        .cloned()
        .or_else(|| library.with(|lib| lib.find_pattern(name)).ok().flatten())
}

/// Notes that `fill` was just used to hatch: a named pattern goes to the
/// front of the library's Recent patterns.
pub fn note_used(library: &LibraryHandle, fill: &FillChoice) {
    if let FillChoice::Named(name) = fill {
        let _ = library.with(|lib| lib.touch_recent_pattern(name));
    }
}

/// The names of the library's patterns, as the `?` of the pattern prompt
/// lists them after the built-in ones.
pub fn library_names(library: &LibraryHandle) -> Vec<String> {
    library
        .with(|lib| lib.patterns().iter().map(|p| p.name().to_owned()).collect())
        .unwrap_or_default()
}

/// What fills the area.
#[derive(Clone, Debug, PartialEq)]
pub enum FillChoice {
    /// A built-in or library pattern, by name (upper case).
    Named(String),
    /// Parallel lines of a given spacing.
    UserDefined,
    Solid,
    /// A gradient of the kind at this index of `hatch_gradient::KINDS`, in
    /// the remembered colours.
    Gradient(usize),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Memory {
    pub fill: FillChoice,
    /// Radians, from the X axis of the coordinate system in force (as
    /// AutoCAD's `HPANG`).
    pub angle: f64,
    pub scale: f64,
    pub spacing: f64,
    pub double: bool,
    pub style: HatchStyle,
    /// In the coordinate system in force (as AutoCAD's `HPORIGIN`).
    pub origin: Point,
    /// Whether a new hatch follows its boundary objects (`HPASSOCIATIVE`).
    pub associative: bool,
    /// Whether each area is hatched on its own (`HPSEPARATE`).
    pub separate: bool,
    /// A pattern taken from the open drawing (the Content Manager's This
    /// drawing), drawn instead of the built-in or library pattern of its
    /// name while that name is the fill. Not saved.
    pub drawing: Option<PatternDef>,
    /// The gradient's kind, angle and colours (`GFNAME` and the rest).
    pub gradient: GradientMemory,
}

/// The name `HPNAME` shows for a user-defined pattern, as in AutoCAD.
const USER_NAME: &str = "_USER";

impl Default for Memory {
    fn default() -> Self {
        Self {
            fill: FillChoice::Named("ANSI31".to_owned()),
            angle: 0.0,
            scale: 1.0,
            spacing: 1.0,
            double: false,
            style: HatchStyle::Normal,
            origin: Point::default(),
            associative: true,
            separate: false,
            drawing: None,
            gradient: GradientMemory::default(),
        }
    }
}

impl Memory {
    /// The name `HPNAME` reports.
    pub fn name(&self) -> String {
        match &self.fill {
            FillChoice::Named(n) => n.clone(),
            FillChoice::UserDefined => USER_NAME.to_owned(),
            FillChoice::Solid => "SOLID".to_owned(),
            FillChoice::Gradient(kind) => KINDS[(*kind).min(KINDS.len() - 1)].1.to_owned(),
        }
    }

    /// Makes `fill` the fill; a pattern taken from the drawing is dropped
    /// when the fill changes.
    pub fn set_fill(&mut self, fill: FillChoice) {
        if self.fill != fill {
            self.drawing = None;
        }
        if let FillChoice::Gradient(kind) = fill {
            self.gradient.kind = kind;
        }
        self.fill = fill;
    }

    /// The pattern taken from the drawing, if it is the fill.
    fn drawing_def(&self, name: &str) -> Option<&PatternDef> {
        self.drawing
            .as_ref()
            .filter(|d| d.name.eq_ignore_ascii_case(name))
    }

    /// Chooses a fill by `HPNAME` text; `None` for a name no pattern has.
    pub fn choice_named(name: &str) -> Option<FillChoice> {
        let upper = name.trim().to_uppercase();
        match upper.as_str() {
            "SOLID" => Some(FillChoice::Solid),
            USER_NAME | "USER" => Some(FillChoice::UserDefined),
            _ if upper.starts_with("GR_") => kind_named(&upper).map(FillChoice::Gradient),
            _ => builtin()
                .find(&upper)
                .map(|d| FillChoice::Named(d.name.to_uppercase())),
        }
    }

    /// Chooses a fill by name, the library's patterns included.
    pub fn choice_named_in(name: &str, library: &LibraryHandle) -> Option<FillChoice> {
        Memory::choice_named(name).or_else(|| {
            pattern_def(library, name.trim()).map(|d| FillChoice::Named(d.name.to_uppercase()))
        })
    }

    /// A hatch of `loops` in the remembered style, fill, angle, scale and
    /// origin, or why there is none. The angle and origin are read in `ccs`,
    /// the coordinate system in force; a named pattern is sized for a drawing
    /// that is `metric` or not (`MEASUREMENT`).
    pub fn hatch(
        &self,
        loops: Vec<HatchLoop>,
        ccs: Ccs,
        metric: bool,
        library: &LibraryHandle,
    ) -> Result<HatchEntity, String> {
        let (angle, origin) = (ccs.angle_to_world(self.angle), ccs.to_world(self.origin));
        let fill = match &self.fill {
            FillChoice::Solid => HatchFill::Solid,
            FillChoice::Gradient(kind) => {
                let mut gradient = self.gradient.clone();
                gradient.kind = *kind;
                let angle = ccs.angle_to_world(gradient.angle);
                HatchFill::Gradient(gradient.gradient(angle))
            }
            FillChoice::UserDefined => HatchFill::Pattern(
                HatchPattern::user_defined(self.spacing, angle, self.double, origin)
                    .map_err(|e| e.to_string())?,
            ),
            FillChoice::Named(name) => {
                let def = self
                    .drawing_def(name)
                    .cloned()
                    .or_else(|| pattern_def(library, name))
                    .ok_or_else(|| format!("The pattern {name} is not known."))?;
                HatchFill::Pattern(
                    HatchPattern::from_definition(
                        &def.for_drawing(metric),
                        PatternType::Predefined,
                        self.scale,
                        angle,
                        origin,
                    )
                    .map_err(|e| e.to_string())?,
                )
            }
        };
        let mut hatch = HatchEntity::new(loops, fill);
        hatch.style = self.style;
        Ok(hatch)
    }
}

const KEYS: [&str; 8] = [
    "hatch_name",
    "hatch_angle",
    "hatch_scale",
    "hatch_spacing",
    "hatch_double",
    "hatch_style",
    "hatch_associative",
    "hatch_separate",
];

/// Take the saved settings, keeping the default for anything missing or not
/// a sensible value.
pub fn load(storage: Option<&dyn eframe::Storage>) -> Memory {
    let mut m = Memory::default();
    let Some(storage) = storage else { return m };
    let text = |key: &str| storage.get_string(key);
    let real = |key: &str| {
        text(key)
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|v| v.is_finite())
    };
    // A name that is not built in may be a library pattern's, which is not
    // open yet: it is kept, and HATCH says so if it is not there.
    let named = |n: String| {
        Memory::choice_named(&n).or_else(|| {
            let n = n.trim();
            (!n.is_empty() && n.chars().count() <= MAX_NAME)
                .then(|| FillChoice::Named(n.to_uppercase()))
        })
    };
    if let Some(choice) = text(KEYS[0]).and_then(named) {
        m.fill = choice;
    }
    if let Some(a) = real(KEYS[1]) {
        m.angle = a;
    }
    if let Some(s) = real(KEYS[2]).filter(|s| *s > 0.0) {
        m.scale = s;
    }
    if let Some(s) = real(KEYS[3]).filter(|s| *s > 0.0) {
        m.spacing = s;
    }
    if let Some(d) = real(KEYS[4]) {
        m.double = d != 0.0;
    }
    if let Some(s) = real(KEYS[5]).and_then(|s| HatchStyle::from_code(s as i64)) {
        m.style = s;
    }
    if let Some(a) = real(KEYS[6]) {
        m.associative = a != 0.0;
    }
    if let Some(s) = real(KEYS[7]) {
        m.separate = s != 0.0;
    }
    m.gradient = crate::hatch_gradient::load(storage);
    m
}

/// Write the settings for the next run.
pub fn save(m: &Memory, storage: &mut dyn eframe::Storage) {
    let values = [
        m.name(),
        m.angle.to_string(),
        m.scale.to_string(),
        m.spacing.to_string(),
        i64::from(m.double).to_string(),
        m.style.code().to_string(),
        i64::from(m.associative).to_string(),
        i64::from(m.separate).to_string(),
    ];
    for (key, value) in KEYS.iter().zip(values) {
        storage.set_string(key, value);
    }
    crate::hatch_gradient::save(&m.gradient, storage);
}

fn real(value: Value) -> f64 {
    match value {
        Value::Real(n) => n,
        Value::Int(n) => n as f64,
        Value::Text(_) => 0.0,
    }
}

/// `HPNAME`, `HPANG`, `HPSCALE`, `HPSPACE`, `HPDOUBLE`, `HPASSOCIATIVE`,
/// `HPSEPARATE` and `HPISLANDDETECTION`.
pub fn variables() -> Vec<SysVar<AppState>> {
    vec![
        SysVar {
            name: "HPNAME",
            description: "Default hatch pattern: a pattern name, SOLID or _USER",
            kind: Kind::Text,
            read_only: false,
            get: |st| Value::Text(st.defaults().hatch.get().name()),
            set: |st, v| {
                let Value::Text(name) = v else { return Ok(()) };
                let choice = Memory::choice_named_in(&name, &st.defaults().library)
                    .ok_or_else(|| format!("The pattern \"{name}\" is not known."))?;
                st.defaults().hatch.change(|m| m.set_fill(choice));
                Ok(())
            },
        },
        SysVar::real(
            "HPANG",
            key!("Default hatch pattern angle, in degrees"),
            (-360.0, 360.0),
            |st| Value::Real(st.defaults().hatch.get().angle.to_degrees()),
            |st, v| {
                st.defaults()
                    .hatch
                    .change(|m| m.angle = real(v).to_radians());
                Ok(())
            },
        ),
        SysVar::real(
            "HPSCALE",
            key!("Default hatch pattern scale"),
            (1e-9, 1e9),
            |st| Value::Real(st.defaults().hatch.get().scale),
            |st, v| {
                st.defaults().hatch.change(|m| m.scale = real(v));
                Ok(())
            },
        ),
        SysVar::real(
            "HPSPACE",
            key!("Default spacing of a user-defined hatch pattern"),
            (1e-9, 1e9),
            |st| Value::Real(st.defaults().hatch.get().spacing),
            |st, v| {
                st.defaults().hatch.change(|m| m.spacing = real(v));
                Ok(())
            },
        ),
        SysVar::int(
            "HPDOUBLE",
            key!("Whether a user-defined hatch pattern is doubled: 0 single, 1 double"),
            (0, 1),
            |st| Value::Int(i64::from(st.defaults().hatch.get().double)),
            |st, v| {
                st.defaults().hatch.change(|m| m.double = real(v) != 0.0);
                Ok(())
            },
        ),
        SysVar::int(
            "HPASSOCIATIVE",
            key!("Whether a new hatch follows its boundary objects: 0 no, 1 yes"),
            (0, 1),
            |st| Value::Int(i64::from(st.defaults().hatch.get().associative)),
            |st, v| {
                st.defaults()
                    .hatch
                    .change(|m| m.associative = real(v) != 0.0);
                Ok(())
            },
        ),
        SysVar::int(
            "HPSEPARATE",
            key!("Whether each area hatched is a hatch of its own: 0 no, 1 yes"),
            (0, 1),
            |st| Value::Int(i64::from(st.defaults().hatch.get().separate)),
            |st, v| {
                st.defaults().hatch.change(|m| m.separate = real(v) != 0.0);
                Ok(())
            },
        ),
        SysVar::int(
            "HPISLANDDETECTION",
            key!("How hatch treats islands: 0 normal, 1 outer, 2 ignore"),
            (0, 2),
            |st| Value::Int(st.defaults().hatch.get().style.code()),
            |st, v| {
                if let Some(style) = HatchStyle::from_code(real(v) as i64) {
                    st.defaults().hatch.change(|m| m.style = style);
                }
                Ok(())
            },
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Saved(std::collections::HashMap<String, String>);

    impl eframe::Storage for Saved {
        fn get_string(&self, key: &str) -> Option<String> {
            self.0.get(key).cloned()
        }

        fn set_string(&mut self, key: &str, value: String) {
            self.0.insert(key.to_owned(), value);
        }

        fn remove_string(&mut self, key: &str) {
            self.0.remove(key);
        }

        fn flush(&mut self) {}
    }

    #[test]
    fn the_settings_survive_a_restart_and_bad_saved_values_are_ignored() {
        let before = Memory {
            fill: FillChoice::Named("ANSI32".into()),
            angle: 0.5,
            scale: 3.0,
            spacing: 2.5,
            double: true,
            style: HatchStyle::Ignore,
            separate: true,
            ..Memory::default()
        };
        let mut saved = Saved::default();
        save(&before, &mut saved);
        assert_eq!(load(Some(&saved)), before);
        use eframe::Storage;
        // A name that is not built in may be a library pattern's: it is kept.
        saved.set_string("hatch_name", "Brick".into());
        assert_eq!(load(Some(&saved)).fill, FillChoice::Named("BRICK".into()));
        saved.set_string("hatch_name", "A_NAME_FAR_TOO_LONG_FOR_A_PATTERN".into());
        saved.set_string("hatch_scale", "-4".into());
        saved.set_string("hatch_style", "9".into());
        saved.set_string("hatch_angle", "nan".into());
        let m = load(Some(&saved));
        assert_eq!(m.fill, FillChoice::Named("ANSI31".into()));
        assert_eq!((m.scale, m.style, m.angle), (1.0, HatchStyle::Normal, 0.0));
    }

    #[test]
    fn the_system_variables_read_and_set_the_settings() {
        let table = crate::sysvars::table();
        let mut state = AppState::new();
        table.set("HPNAME", "ansi32", &mut state).unwrap();
        table.set("HPANG", "45", &mut state).unwrap();
        table.set("HPSCALE", "2.5", &mut state).unwrap();
        table.set("HPDOUBLE", "1", &mut state).unwrap();
        table.set("HPISLANDDETECTION", "1", &mut state).unwrap();
        let m = state.defaults().hatch.get();
        assert_eq!(m.fill, FillChoice::Named("ANSI32".into()));
        assert!((m.angle - std::f64::consts::FRAC_PI_4).abs() < 1e-12);
        assert_eq!((m.scale, m.double, m.style), (2.5, true, HatchStyle::Outer));
        assert_eq!(
            table.get("HPNAME", &state),
            Ok(Value::Text("ANSI32".into()))
        );
        assert!(table.set("HPNAME", "nosuch", &mut state).is_err());
        assert!(table.set("HPSCALE", "0", &mut state).is_err());
        assert!(table.set("HPISLANDDETECTION", "3", &mut state).is_err());
        table.set("HPNAME", "solid", &mut state).unwrap();
        assert_eq!(state.defaults().hatch.get().fill, FillChoice::Solid);
        table.set("HPNAME", "_user", &mut state).unwrap();
        assert_eq!(state.defaults().hatch.get().fill, FillChoice::UserDefined);
    }

    #[test]
    fn a_hatch_is_made_in_the_remembered_style() {
        let mut m = Memory {
            scale: 10.0,
            angle: std::f64::consts::FRAC_PI_4,
            style: HatchStyle::Outer,
            ..Memory::default()
        };
        let h = m
            .hatch(Vec::new(), Ccs::WORLD, false, &LibraryHandle::default())
            .unwrap();
        assert_eq!(h.style, HatchStyle::Outer);
        let HatchFill::Pattern(p) = &h.fill else {
            panic!("pattern");
        };
        // The same numbers AutoCAD stored for ANSI31 at scale 10 and 45 degrees.
        assert!((p.lines[0].offset[0] + 1.25).abs() < 1e-12);
        m.fill = FillChoice::Solid;
        assert_eq!(
            m.hatch(Vec::new(), Ccs::WORLD, false, &LibraryHandle::default())
                .unwrap()
                .fill,
            HatchFill::Solid
        );
        m.fill = FillChoice::Named("NOSUCH".into());
        assert!(m
            .hatch(Vec::new(), Ccs::WORLD, false, &LibraryHandle::default())
            .is_err());
    }

    #[test]
    fn a_pattern_is_sized_for_a_metric_drawing() {
        let mut m = Memory::default();
        let gap = |m: &Memory, metric: bool| {
            let h = m
                .hatch(Vec::new(), Ccs::WORLD, metric, &LibraryHandle::default())
                .unwrap();
            let HatchFill::Pattern(p) = &h.fill else {
                panic!("pattern");
            };
            (
                p.lines[0].offset[0].hypot(p.lines[0].offset[1]),
                p.scale_or_spacing,
            )
        };
        m.fill = FillChoice::Named("ANSI31".into());
        // acadiso.pat's ANSI31: 3.175 mm at scale 1, and the scale stays 1.
        assert!((gap(&m, true).0 - 3.175).abs() < 1e-12);
        assert_eq!(gap(&m, true).1, 1.0);
        assert!((gap(&m, false).0 - 0.125).abs() < 1e-12);
        m.fill = FillChoice::Named("STANDARD".into());
        assert!((gap(&m, true).0 - 2.0).abs() < 1e-12);
        assert!((gap(&m, false).0 - 2.0 / 25.4).abs() < 1e-12);
    }
}
