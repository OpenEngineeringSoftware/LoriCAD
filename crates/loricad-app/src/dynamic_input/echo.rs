//! What the command line shows for an answer given in the dynamic-input
//! fields: the values typed or locked, as AutoCAD writes them, never the
//! point they were turned into (which goes back to the command as `#x,y`).
use loricad_commands::{Prompt, Wants};

use super::{field_text, DynamicInputState, Field};
use crate::coordinates::Reading;
use crate::dynamic_settings::DynamicInputSettings;

impl DynamicInputState {
    /// The text to show for the point the fields give: a number alone (a
    /// distance, a length), `@distance<angle` when both were given, `<angle`
    /// for an angle alone, and `@x,y` (or `x,y`, absolute) for X and Y.
    /// `None` when what goes back to the command is already what was typed.
    pub fn echo(
        &self,
        ask: &Prompt,
        settings: &DynamicInputSettings,
        reading: impl Into<Reading>,
    ) -> Option<String> {
        let reading = reading.into();
        if ask.wants != Wants::Point {
            return None;
        }
        if let Some(point) = self.locked_coordinate.filter(|_| self.draft.is_empty()) {
            return Some(reading.show_point(point));
        }
        // A field's text: as typed in the field being typed in, else locked.
        let given = |field: Field| {
            if self.active == Some(field) && !self.draft.trim().is_empty() {
                return Some(self.draft.trim().to_owned());
            }
            let locked = self.locks.get(&field);
            locked.map(|value| match self.typed.get(&field) {
                Some(text) => text.clone(),
                None => field_text(field, *value, &reading.units),
            })
        };
        match self.active? {
            Field::X | Field::Y => {
                given(Field::X).or(given(Field::Y))?;
                // The one not given is the pointer's, as the field showed it.
                let shown = |field| {
                    given(field).or_else(|| {
                        let value = self.value(field, ask, settings, reading)?;
                        Some(field_text(field, value, &reading.units))
                    })
                };
                let relative = ask.base.is_some() && !settings.pointer_absolute;
                let at = if relative { "@" } else { "" };
                Some(format!("{at}{},{}", shown(Field::X)?, shown(Field::Y)?))
            }
            Field::Distance | Field::Angle => match (given(Field::Distance), given(Field::Angle)) {
                (Some(distance), Some(angle)) => Some(format!("@{distance}<{angle}")),
                (Some(distance), None) => Some(distance),
                (None, Some(angle)) => Some(format!("<{angle}")),
                (None, None) => given(Field::Length),
            },
            Field::Coordinate | Field::Number | Field::Text | Field::Keyword => None,
            // Any other length shows alone.
            field => given(field),
        }
    }
}

#[cfg(test)]
impl crate::state::AppState {
    /// Answer the prompt as if `text` were typed at the cursor, showing it
    /// as typed.
    pub(crate) fn answer_dynamic(&mut self, text: &str) -> Result<(), String> {
        self.answer_dynamic_as(text, text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::AppState;
    use loricad_core::{Point, Units};

    /// What the command line shows after the second point of a line (or a
    /// rectangle's corner) is given in the fields: `typed` in order, Tab
    /// between them, then Enter.
    fn shown(rectangle: bool, fields: &[(Field, &str)]) -> String {
        let mut state = AppState::new();
        if rectangle {
            state.start_command("Rectangle", crate::rectangle::draw_rectangle);
        } else {
            state.start_command("Line", crate::draw::draw_line);
        }
        state.settle_command();
        state.answer_dynamic("100,200").unwrap();
        state.settle_command();
        let ask = state.waiting().unwrap().clone();
        let settings = state.settings.dynamic_input.clone();
        let order = state.docs[0].dynamic_input.fields(&ask, &settings);
        let input = &mut state.docs[0].dynamic_input;
        input.cursor = Some(Point::new(130.0, 240.0));
        for (i, (field, text)) in fields.iter().enumerate() {
            input.begin(*field);
            input.draft = (*text).into();
            if i + 1 < fields.len() {
                input.cycle(&order, false, &Units::default()).unwrap();
            }
        }
        state.commit_dynamic_input();
        state.settle_command();
        assert_eq!(state.session().document().len(), 1, "the point was taken");
        state.cmdline.log.last().unwrap().to_string()
    }

    #[test]
    fn the_command_line_shows_what_was_typed_not_the_point_it_gave() {
        let ends = |text: &str, with: &str| assert!(text.ends_with(with), "{text}");
        ends(&shown(false, &[(Field::Distance, "10")]), ": 10");
        ends(
            &shown(false, &[(Field::Distance, "10"), (Field::Angle, "90")]),
            ": @10<90",
        );
        ends(&shown(false, &[(Field::Angle, "45")]), ": <45");
        ends(
            &shown(true, &[(Field::X, "10"), (Field::Y, "20")]),
            ": @10,20",
        );
        // The pointer gives the field not typed, as the field showed it.
        let x_only = shown(true, &[(Field::X, "10")]);
        assert!(
            x_only.contains(": @10,") && !x_only.contains('#'),
            "{x_only}"
        );
    }
}
