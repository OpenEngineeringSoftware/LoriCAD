//! Asking for a distance or an angle. With no base point to measure from,
//! the user may still pick two points, as in AutoCAD: the first answers the
//! question, a second prompt rubber-bands from it, and the length or the
//! direction between the two is the value.

use loricad_core::key;

use super::{Answer, Cancelled, Editor, NumberOrPoint, Options, Wants};

impl Editor {
    /// A length: typed, picked from the base point, or (with no base point)
    /// measured between two picked points.
    pub fn ask_distance(&self, options: impl Into<Options<f64>>) -> Result<Answer<f64>, Cancelled> {
        self.ask_measured(Wants::Distance, options.into())
    }

    /// An angle in radians, counter-clockwise: typed, picked from the base
    /// point, or (with no base point) the direction between two picked points.
    pub fn ask_angle(&self, options: impl Into<Options<f64>>) -> Result<Answer<f64>, Cancelled> {
        self.ask_measured(Wants::Angle, options.into())
    }

    fn ask_measured(&self, wants: Wants, options: Options<f64>) -> Result<Answer<f64>, Cancelled> {
        if options.base.is_some() {
            return self.ask_number_of(wants, options);
        }
        loop {
            // With no base point, a pick comes back as the point itself.
            let first = match self.ask_number_or_point(wants, options.clone())? {
                Answer::Value(NumberOrPoint::Point(first)) => first,
                Answer::Value(NumberOrPoint::Number(n)) => return Ok(Answer::Value(n)),
                Answer::Keyword(k) => return Ok(Answer::Keyword(k)),
                Answer::Enter => return Ok(Answer::Enter),
            };
            // The second point is asked as a value measured from the first,
            // so the UI works it out as it does for a prompt with a base
            // point (an amount to turn by counts from the system's X axis).
            let mut second = Options::new(key!("Specify second point")).base(first);
            second.turn = options.turn;
            if let Answer::Value(n) = self.ask_number_of(wants, second)? {
                return Ok(Answer::Value(n));
            }
            // Enter at the second point asks the question again.
        }
    }
}
