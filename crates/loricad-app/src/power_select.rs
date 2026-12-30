//! Power Select (AutoCAD's QSELECT): pick objects by kind and one property,
//! such as every circle whose diameter is 6, or by a type of a plugin's and
//! one of its fields, such as every DN50 valve. This is the pure part; the
//! dialog is `app/power_select_dialog.rs`.

mod read;
mod wildcard;

use std::collections::{BTreeSet, HashSet};

use loricad_core::{Document, EntityId, Object, Units};

use crate::object_group::Group;
use crate::plugin_rows::Key;
use crate::plugins::object_decl::FieldKind;
use crate::plugins::{Catalogue, ObjectKind};
use crate::properties::{self, Field, Unit};
use loricad_ui::key;
use read::{read, show, Reading};
pub(crate) use wildcard::wildcard_match;

/// Which objects the search looks through.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Scope {
    #[default]
    Drawing,
    Selection,
}

/// A property the search can test.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prop {
    Layer,
    Color,
    Linetype,
    Lineweight,
    LinetypeScale,
    Field(Field),
    /// A field a plugin declares for the type that is looked for, by its place
    /// among them.
    Data(usize, FieldKind),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Operator {
    #[default]
    Equals,
    NotEqual,
    Greater,
    Less,
    /// `*` and `?`, for text.
    Wildcard,
    /// Every object of the kind, whatever the property.
    All,
}

impl Operator {
    pub fn label(self) -> &'static str {
        match self {
            Operator::Equals => key!("= Equals"),
            Operator::NotEqual => key!("<> Not Equal to"),
            Operator::Greater => key!("> Greater than"),
            Operator::Less => key!("< Less than"),
            Operator::Wildcard => key!("Wildcard Match"),
            Operator::All => key!("*  Select All"),
        }
    }
}

/// What the dialog has set.
#[derive(Clone, Debug)]
pub struct Draft {
    pub scope: Scope,
    /// The kind of object, or `None` for any. A built-in kind takes every
    /// object of it, those plugins made too.
    pub kind: Option<Group>,
    pub prop: Prop,
    pub operator: Operator,
    pub value: String,
    /// Include what matches in the new selection (else exclude it).
    pub include: bool,
    /// Add to the current selection instead of replacing it.
    pub append: bool,
}

impl Default for Draft {
    fn default() -> Self {
        Draft {
            scope: Scope::Drawing,
            kind: None,
            prop: Prop::Layer,
            operator: Operator::Equals,
            value: String::new(),
            include: true,
            append: false,
        }
    }
}

/// What the lists of the dialog are for.
pub type Shown = (Scope, Option<Group>, Prop);

/// The dialog's state: whether it is open, hidden while objects are picked
/// for it, and what it has set.
#[derive(Default)]
pub struct Dialog {
    pub open: bool,
    /// Hidden while the user picks the objects to search.
    pub picking: bool,
    pub draft: Draft,
    /// What the lists were built for; when it changes the value is reset.
    pub shown: Option<Shown>,
    /// The values found for `shown`, and for which state of the drawing.
    pub values: Option<(Key, Shown, Vec<String>)>,
}

impl Prop {
    pub fn label(self, rows: &[properties::Row]) -> String {
        match self {
            Prop::Layer => key!("Layer").to_owned(),
            Prop::Color => key!("Color").to_owned(),
            Prop::Linetype => key!("Linetype").to_owned(),
            Prop::Lineweight => key!("Lineweight").to_owned(),
            Prop::LinetypeScale => key!("Linetype scale").to_owned(),
            Prop::Field(f) => rows
                .iter()
                .find(|r| r.field == f)
                .map_or_else(|| format!("{f:?}"), |r| r.label.to_owned()),
            // Named by its declaration, in `props_for`.
            Prop::Data(..) => String::new(),
        }
    }

    /// The unit of a number property; `None` for text.
    fn unit(self) -> Option<Unit> {
        match self {
            Prop::Layer | Prop::Color | Prop::Linetype | Prop::Lineweight | Prop::Data(..) => None,
            Prop::LinetypeScale => Some(Unit::Factor),
            Prop::Field(f) => Some(f.unit()),
        }
    }

    /// Whether the value is typed (a number) rather than picked from what
    /// the drawing has.
    pub fn typed(self) -> bool {
        matches!(
            self.unit(),
            Some(Unit::Length | Unit::Angle | Unit::Turn | Unit::Area | Unit::Count | Unit::Factor)
        ) || matches!(self, Prop::Data(_, FieldKind::Number))
    }

    /// The number typed for it, in the drawing's units.
    fn number(self, units: &Units, text: &str) -> Option<f64> {
        match self.unit() {
            Some(unit) => properties::parse(units, unit, text),
            None => text.trim().parse().ok().filter(|n: &f64| n.is_finite()),
        }
    }

    /// Whether its label and values are the plugin's own words, which are not
    /// translated.
    pub fn is_plugins(self) -> bool {
        matches!(self, Prop::Data(..))
    }

    /// Operators that make sense for the property.
    pub fn operators(self) -> &'static [Operator] {
        use Operator::*;
        if self.typed() {
            &[Equals, NotEqual, Greater, Less, All]
        } else if matches!(
            self,
            Prop::Layer | Prop::Linetype | Prop::Data(_, FieldKind::Text | FieldKind::Choice)
        ) {
            &[Equals, NotEqual, Wildcard, All]
        } else {
            &[Equals, NotEqual, All]
        }
    }
}

/// What `object` reads for a property of its own, as the Properties panel
/// shows it; nothing for one it has no value for.
pub(crate) fn shown(document: &Document, object: &Object, prop: Prop) -> Option<String> {
    show(document.units(), prop, &read(document, object, prop, None))
}

/// The drawing a search is made in.
pub struct Search<'a> {
    pub document: &'a Document,
    /// The types plugins declare.
    pub catalogue: &'a Catalogue,
    pub selection: &'a BTreeSet<EntityId>,
}

impl<'a> Search<'a> {
    /// The objects the search looks through: the selectable ones of the space
    /// being edited, or those of them that are selected.
    fn candidates(&self, scope: Scope) -> impl Iterator<Item = &'a Object> {
        let selection = self.selection;
        self.document
            .selectable_objects()
            .filter(move |o| scope == Scope::Drawing || selection.contains(&o.id))
    }

    /// The type a group stands for, if it is a plugin's.
    fn plugins_type(&self, kind: Option<Group>) -> Option<&'a ObjectKind> {
        match kind? {
            Group::Type(id) => self.catalogue.get(id),
            Group::Kind(_) => None,
        }
    }

    fn is_a(&self, object: &Object, kind: Option<Group>) -> bool {
        match kind {
            None => true,
            Some(Group::Kind(kind)) => object.entity.kind() == kind,
            Some(Group::Type(_)) => {
                (self.plugins_type(kind)).is_some_and(|k| k.on(self.document, object.id).is_some())
            }
        }
    }

    /// The kinds of object in scope, alphabetically by name, then the types
    /// of plugins.
    pub fn kinds_in(&self, scope: Scope) -> Vec<Group> {
        let (mut kinds, mut types) = (BTreeSet::new(), HashSet::new());
        for object in self.candidates(scope) {
            kinds.insert(object.entity.kind());
            let of = self.catalogue.all_of(self.document, object.id);
            types.extend(of.map(|k| k.id));
        }
        let declared = self.catalogue.kinds().iter().map(|k| k.id);
        let types = declared.filter(|id| types.contains(id)).map(Group::Type);
        kinds.into_iter().map(Group::Kind).chain(types).collect()
    }

    /// The properties offered for `kind`: the fields a plugin's type
    /// declares, then layer, colour and the other common ones, then those the
    /// kind's objects show in the Properties panel.
    pub fn props_for(&self, scope: Scope, kind: Option<Group>) -> Vec<(Prop, String)> {
        let mut rows: Vec<properties::Row> = Vec::new();
        if kind.is_some() {
            for o in self.candidates(scope).filter(|o| self.is_a(o, kind)) {
                for row in properties::rows(&o.entity) {
                    if !rows.iter().any(|r| r.field == row.field) {
                        rows.push(*row);
                    }
                }
            }
        }
        let mut props = vec![
            Prop::Color,
            Prop::Layer,
            Prop::Linetype,
            Prop::LinetypeScale,
            Prop::Lineweight,
        ];
        props.extend(rows.iter().map(|r| Prop::Field(r.field)));
        let declared = self.plugins_type(kind).map(|k| k.decl.field.iter());
        let declared = declared.into_iter().flatten().enumerate();
        declared
            .map(|(at, field)| (Prop::Data(at, field.kind), field.label.clone()))
            .chain(props.into_iter().map(|p| (p, p.label(&rows))))
            .collect()
    }

    /// The values objects of the draft's kind have for its property, as the
    /// dialog lists them.
    pub fn values_present(&self, units: &Units, draft: &Draft) -> Vec<String> {
        let kind = self.plugins_type(draft.kind);
        let mut seen = HashSet::new();
        self.candidates(draft.scope)
            .filter(|o| self.is_a(o, draft.kind))
            .filter_map(|o| {
                let reading = read(self.document, o, draft.prop, kind);
                show(units, draft.prop, &reading)
            })
            .filter(|text| seen.insert(text.clone()))
            .collect()
    }

    /// The objects the draft selects: of the kind and passing the test
    /// (Include) or everything else in scope (Exclude).
    pub fn run(&self, units: &Units, draft: &Draft) -> Vec<EntityId> {
        let kind = self.plugins_type(draft.kind);
        self.candidates(draft.scope)
            .filter(|o| {
                let hit = self.is_a(o, draft.kind)
                    && passes(units, draft, &read(self.document, o, draft.prop, kind));
                hit == draft.include
            })
            .map(|o| o.id)
            .collect()
    }
}

/// What the dialog offers.
pub struct Lists {
    pub kinds: Vec<Group>,
    pub props: Vec<(Prop, String)>,
    pub values: Vec<String>,
}

impl Dialog {
    /// The lists for the draft, after putting right what it holds that is not
    /// in them. `key` is the state of the drawing: the values are kept with it.
    pub fn lists(&mut self, search: &Search, units: &Units, key: Key) -> Lists {
        let draft = &mut self.draft;
        if search.selection.is_empty() {
            draft.scope = Scope::Drawing;
        }
        let kinds = search.kinds_in(draft.scope);
        if draft.kind.is_some_and(|k| !kinds.contains(&k)) {
            draft.kind = None;
        }
        let props = search.props_for(draft.scope, draft.kind);
        if !props.iter().any(|(p, _)| *p == draft.prop) {
            draft.prop = props.first().map_or(Prop::Layer, |(p, _)| *p);
        }
        if !draft.prop.operators().contains(&draft.operator) {
            draft.operator = Operator::Equals;
        }
        let now = (draft.scope, draft.kind, draft.prop);
        let values = match self.values.take() {
            Some((k, shown, values)) if (k, shown) == (key, now) => values,
            _ => search.values_present(units, draft),
        };
        self.values = Some((key, now, values.clone()));
        if self.shown != Some(now) {
            self.shown = Some(now);
            draft.value = values.first().cloned().unwrap_or_default();
        }
        Lists {
            kinds,
            props,
            values,
        }
    }
}

/// Whether the typed value can be used with the operator.
pub fn value_is_usable(units: &Units, draft: &Draft) -> bool {
    match draft.operator {
        Operator::All => true,
        _ if draft.prop.typed() => draft.prop.number(units, &draft.value).is_some(),
        // An empty text is a value a plugin's field can have.
        Operator::Equals | Operator::NotEqual if draft.prop.is_plugins() => true,
        _ => !draft.value.is_empty(),
    }
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-6 * b.abs().max(1.0)
}

/// Whether an object reading passes the draft's test.
fn passes(units: &Units, draft: &Draft, reading: &Reading) -> bool {
    if draft.operator == Operator::All {
        return true;
    }
    match reading {
        Reading::Missing => draft.operator == Operator::NotEqual,
        Reading::Number(n) => {
            let target = match draft.prop.unit() {
                _ if draft.prop.typed() => draft.prop.number(units, &draft.value),
                // Picked from a list: the value is as the list shows it.
                Some(unit) => (0..=64)
                    .map(f64::from)
                    .find(|v| properties::format(units, unit, *v) == draft.value),
                None => None,
            };
            let Some(target) = target else { return false };
            match draft.operator {
                Operator::Equals => close(*n, target),
                Operator::NotEqual => !close(*n, target),
                Operator::Greater => *n > target && !close(*n, target),
                Operator::Less => *n < target && !close(*n, target),
                _ => false,
            }
        }
        Reading::Text(t) => match draft.operator {
            Operator::Equals => t.eq_ignore_ascii_case(&draft.value),
            Operator::NotEqual => !t.eq_ignore_ascii_case(&draft.value),
            Operator::Wildcard => wildcard_match(&draft.value, t),
            _ => false,
        },
    }
}

#[cfg(test)]
#[path = "power_select_tests.rs"]
mod tests;
