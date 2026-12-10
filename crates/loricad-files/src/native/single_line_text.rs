//! Native single-line text, including its placement and two-point alignment.

use loricad_core::{SingleLineText, TextAlignment, TextAlignmentMode};
use serde::{Deserialize, Serialize};

use super::attribute::AttributeTextDto;
use super::entity::invalid;
use super::linework_point::LineworkPoint;
use super::text::is_zero;
use crate::FileError;

#[derive(Serialize, Deserialize)]
pub(super) struct SingleLineTextDto {
    contents: String,
    placement: AttributeTextDto,
    #[serde(default, skip_serializing_if = "is_zero")]
    elevation: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    alignment: Option<TextAlignmentDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    baseline_offset: Option<f64>,
}

#[derive(Serialize, Deserialize)]
struct TextAlignmentDto {
    mode: TextAlignmentModeDto,
    second: LineworkPoint,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum TextAlignmentModeDto {
    Align,
    Fit,
}

impl SingleLineTextDto {
    pub(super) fn of(text: &SingleLineText) -> Self {
        Self {
            contents: text.contents.clone(),
            placement: AttributeTextDto::of(&text.placement),
            elevation: text.placement.position.z,
            baseline_offset: text.baseline_offset,
            alignment: text.alignment.map(|a| TextAlignmentDto {
                mode: match a.mode {
                    TextAlignmentMode::Align => TextAlignmentModeDto::Align,
                    TextAlignmentMode::Fit => TextAlignmentModeDto::Fit,
                },
                second: a.second.into(),
            }),
        }
    }

    pub(super) fn text(&self) -> Result<SingleLineText, FileError> {
        let alignment = self
            .alignment
            .as_ref()
            .map(|a| -> Result<TextAlignment, FileError> {
                Ok(TextAlignment {
                    mode: match a.mode {
                        TextAlignmentModeDto::Align => TextAlignmentMode::Align,
                        TextAlignmentModeDto::Fit => TextAlignmentMode::Fit,
                    },
                    second: a.second.into_point()?,
                })
            })
            .transpose()?;
        if !self.elevation.is_finite() {
            return invalid("text elevation is not finite");
        }
        let mut placement = self.placement.text()?;
        placement.position.z = self.elevation;
        let text = SingleLineText {
            contents: self.contents.clone(),
            placement,
            alignment,
            baseline_offset: self.baseline_offset,
        };
        text.validate()
            .or_else(|why| invalid(format!("single-line text is not valid: {why}")))?;
        Ok(text)
    }
}
