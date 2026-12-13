//! The words for what an import left out or changed. The reader's report is
//! typed counts; this turns it into the short sentences the user sees, in a
//! stable order, one per kind and never one per object.

use loricad_dwg::{Degradation, ImportReport, Skipped};

use super::convert::Refused;
use crate::{block_import, plural};

/// One sentence for a kind of skipped object, or `None` for the unsupported
/// types, which are summed into a single sentence by the caller.
fn skipped(why: &Skipped, count: u64) -> Option<String> {
    Some(match why {
        // Several kinds are summed into one sentence by the caller.
        Skipped::Unsupported(_) => return None,
        Skipped::NonPlanar => format!(
            "Skipped {} lying in a tilted plane or at more than one height.",
            plural(count, "object")
        ),
        Skipped::Invisible => format!("Skipped {} marked invisible.", plural(count, "object")),
        Skipped::PaperSpace => format!(
            "Skipped {} in paper space (layouts are not imported yet).",
            plural(count, "object")
        ),
        Skipped::ExternalReference => block_import::external_references(count),
        Skipped::InvalidGeometry => {
            format!("Skipped {} with damaged geometry.", plural(count, "object"))
        }
        Skipped::DegeneratePolyline => {
            format!(
                "Skipped {} with fewer than two points.",
                plural(count, "polyline")
            )
        }
    })
}

/// What the conversion noted that the reader's report does not cover.
#[derive(Default)]
pub(super) struct Notes {
    /// Layers renamed because another had the same name (compared ignoring case).
    pub renamed_layers: usize,
    /// What reading the linetype definitions has to report.
    pub linetypes: crate::linetype_import::Imported,
    /// What building the blocks left out, worded.
    pub blocks: Vec<String>,
    /// Ellipses whose values make none (an arc turning more than once).
    pub bad_ellipses: usize,
    /// Splines whose values make none.
    pub bad_splines: usize,
    /// Splines stored by their fit points alone that could not be fitted.
    pub fit_splines: usize,
    /// Text whose values make none.
    pub bad_text: usize,
    pub bad_hatches: usize,
    /// Circles, arcs and ellipses whose plane is seen edge-on from above.
    pub edge_on: usize,
}

impl Notes {
    pub(super) fn refused(&mut self, why: Refused) {
        match why {
            Refused::Ellipse => self.bad_ellipses += 1,
            Refused::Spline => self.bad_splines += 1,
            Refused::FitSpline => self.fit_splines += 1,
            Refused::Text => self.bad_text += 1,
            Refused::Hatch => self.bad_hatches += 1,
            Refused::EdgeOn => self.edge_on += 1,
        }
    }
}

fn degraded(how: Degradation, count: u64) -> String {
    match how {
        Degradation::ElevationFlattened => format!(
            "Flattened {} that sat above, below or tilted off the drawing plane.",
            plural(count, "object")
        ),
        Degradation::HatchAssociationsDetached => format!(
            "Kept the boundaries of {} without their links to source objects.",
            plural(count, "associative hatch object")
        ),
        Degradation::MissingLinetype => format!(
            "{} named a linetype that is not in the drawing; they follow their layer instead.",
            plural(count, "object")
        ),
        Degradation::SplineFrameVertices => format!(
            "{} lost the control points of a fitted curve; the fitted curve itself was kept.",
            plural(count, "polyline")
        ),
        Degradation::AnonymousBlock => block_import::anonymous_references(count),
        Degradation::TextFitApproximated => format!(
            "{} set \"aligned\" or \"fit\" between two points was read as ordinary text along that line.",
            plural(count, "text")
        ),
        Degradation::TextCodePageGuessed => "The drawing's text is in a code page that is not read yet: \
            letters other than plain ASCII (accents, other alphabets) may be wrong."
            .to_owned(),
    }
}

/// How many objects the report says were shown from above.
pub(super) fn flattened(report: &ImportReport) -> usize {
    let count = report
        .degraded
        .get(&Degradation::ElevationFlattened)
        .copied()
        .unwrap_or(0);
    usize::try_from(count).unwrap_or(usize::MAX)
}

/// The sentences for a report: what was skipped, then what was changed.
pub(super) fn words(report: &ImportReport) -> Vec<String> {
    let mut out = Vec::new();
    let unsupported: Vec<(&String, u64)> = report
        .skipped
        .iter()
        .filter_map(|(why, &n)| match why {
            Skipped::Unsupported(name) => Some((name, n)),
            _ => None,
        })
        .collect();
    if !unsupported.is_empty() {
        let total: u64 = unsupported.iter().map(|(_, n)| n).sum();
        let kinds: Vec<String> = unsupported
            .iter()
            .map(|(name, n)| format!("{n} {name}"))
            .collect();
        out.push(format!(
            "Skipped {} that this version cannot import yet: {}.",
            plural(total, "object"),
            kinds.join(", ")
        ));
    }
    out.extend(
        report
            .skipped
            .iter()
            .filter_map(|(why, &n)| skipped(why, n)),
    );
    out.extend(report.degraded.iter().map(|(&how, &n)| degraded(how, n)));
    out
}

/// The sentences for what the conversion itself changed.
pub(super) fn conversion_words(notes: &Notes) -> Vec<String> {
    let mut out = Vec::new();
    if notes.renamed_layers > 0 {
        out.push(format!(
            "Renamed {} whose names repeated another layer's name (ignoring case).",
            plural(notes.renamed_layers as u64, "layer")
        ));
    }
    out.extend(notes.linetypes.warnings());
    out.extend(notes.blocks.iter().cloned());
    if notes.bad_ellipses > 0 {
        out.push(format!(
            "Skipped {} whose values make no ellipse.",
            plural(notes.bad_ellipses as u64, "ellipse")
        ));
    }
    if notes.edge_on > 0 {
        out.push(format!(
            "Skipped {} whose plane is seen edge-on, so it has no shape from above.",
            plural(notes.edge_on as u64, "object")
        ));
    }
    if notes.bad_splines > 0 {
        out.push(format!(
            "Skipped {} whose values make no spline.",
            plural(notes.bad_splines as u64, "spline")
        ));
    }
    if notes.bad_hatches > 0 {
        out.push(format!(
            "Skipped {} with invalid hatch geometry or pattern data.",
            plural(notes.bad_hatches as u64, "hatch object")
        ));
    }
    if notes.bad_text > 0 {
        out.push(format!(
            "Skipped {} whose values make no text.",
            plural(notes.bad_text as u64, "text object")
        ));
    }
    if notes.fit_splines > 0 {
        out.push(format!(
            "Skipped {} stored by fit points with end tangents or not cubic (only cubic fits without end tangents are rebuilt).",
            plural(notes.fit_splines as u64, "spline")
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use loricad_dwg::DwgVersion;

    fn report() -> ImportReport {
        let mut r = ImportReport::new(DwgVersion::R2013);
        r.skipped.insert(Skipped::Unsupported("TEXT".into()), 3);
        r.skipped.insert(Skipped::Unsupported("INSERT".into()), 1);
        r.skipped.insert(Skipped::PaperSpace, 2);
        r.skipped.insert(Skipped::NonPlanar, 1);
        r.degraded.insert(Degradation::ElevationFlattened, 4);
        r
    }

    #[test]
    fn one_sentence_per_kind_in_a_fixed_order() {
        let words = words(&report());
        assert_eq!(
            words,
            [
                "Skipped 4 objects that this version cannot import yet: 1 INSERT, 3 TEXT.",
                "Skipped 1 object lying in a tilted plane or at more than one height.",
                "Skipped 2 objects in paper space (layouts are not imported yet).",
                "Flattened 4 objects that sat above, below or tilted off the drawing plane.",
            ]
        );
    }

    #[test]
    fn conversion_notes() {
        let notes = Notes {
            renamed_layers: 1,
            blocks: Vec::new(),
            bad_ellipses: 2,
            bad_splines: 1,
            fit_splines: 3,
            ..Notes::default()
        };
        assert_eq!(
            conversion_words(&notes),
            [
                "Renamed 1 layer whose names repeated another layer's name (ignoring case).",
                "Skipped 2 ellipses whose values make no ellipse.",
                "Skipped 1 spline whose values make no spline.",
                "Skipped 3 splines stored by fit points with end tangents or not cubic (only cubic fits without end tangents are rebuilt).",
            ]
        );
        assert!(conversion_words(&Notes::default()).is_empty());
    }

    #[test]
    fn nothing_to_say_when_nothing_was_lost() {
        assert!(words(&ImportReport::new(DwgVersion::R2018)).is_empty());
    }
}
