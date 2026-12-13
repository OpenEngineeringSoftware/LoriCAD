//! A safe reader for AutoCAD DWG files: AC1014 (R14), AC1015 (2000), AC1018
//! (2004), AC1021 (2007), AC1024 (2010), AC1027 (2013) and AC1032 (2018 and
//! later).
//!
//! This crate knows nothing about LoriCAD. It depends on nothing else in
//! the workspace and has no dependencies at all, so it can be lifted out and
//! used on its own. Every size and offset in a file is untrusted: reads are
//! bounded, arithmetic is checked, allocations are capped by [`DwgLimits`],
//! and a long read can be cancelled.
//!
//! The binary layout follows the *Open Design Specification for .dwg files*
//! (version 5.4.1).
//!
//! What exists so far:
//!
//! - the container: [`Container::open`] verifies the file header and page
//!   maps (before R2004 the section locators), and
//!   [`Container::read_section`] returns a logical section such as
//!   `AcDb:Header` or `AcDb:AcDbObjects`, decompressed and checksum-verified;
//! - the object database: [`Inventory::read`] lists every object with its
//!   type, owner and layer, after checking each one's envelope and CRC;
//! - the drawing: [`Drawing::read`] returns the layers, the flat shapes of
//!   model space (lines, circles, arcs, ellipses, splines, polylines and block
//!   references) in
//!   drawing order, the named blocks with their shapes, the header's unit
//!   settings, and an [`ImportReport`] of everything else. Text (TEXT and
//!   MTEXT, with the style table) is read, and so are the anonymous blocks a
//!   reference places (as ordinary blocks); paper space and the rest are
//!   counted, not read.

mod anonymous;
mod attrib;
mod bit;
mod chain;
mod checksum;
mod checksum21;
mod classes;
mod codepage;
mod common;
mod compression;
mod compression21;
mod container;
mod container21;
mod cursor;
mod database;
mod drawing;
mod entities;
mod error;
mod face;
mod flat;
mod framed;
mod geometry;
mod groups;
mod handles;
mod hatch;
mod header;
pub use groups::{DwgGroup, GROUP_TREE_KEY, GROUP_TREE_TAG};
mod insert;
mod inventory;
mod limits;
mod lineweight;
mod mask;
mod mesh;
mod object;
mod pages21;
mod pass;
mod polylines;
mod r14;
#[cfg(test)]
mod r14_entity_tests;
#[cfg(test)]
mod r14_tests;
#[cfg(test)]
mod r2000_tests;
#[cfg(test)]
mod r2004_tests;
#[cfg(test)]
mod r2007_tests;
mod report;
mod section_map;
mod sections;
mod shapes;
mod spline;
mod tables;
#[cfg(test)]
mod testkit;
mod text;
mod types;
mod version;

pub use classes::{ClassRecord, ClassRegistry};
pub use container::{section_names, Container};
pub use drawing::{Drawing, DwgBlock, DwgColor, DwgEntity, DwgLayer, DwgLinetype};
pub use error::{DwgError, DwgErrorKind, DwgStage};
pub use handles::DwgHandle;
pub use hatch::{
    DwgHatch, DwgHatchBoundary, DwgHatchEdge, DwgHatchLoop, DwgHatchPattern, DwgHatchSpline,
    DwgPatternLine,
};
pub use header::DwgHeader;
pub use inventory::{Inventory, ObjectSummary};
pub use limits::DwgLimits;
pub use lineweight::DwgLineweight;
pub use report::{Degradation, ImportReport, Normalization, Skipped};
pub use section_map::SectionInfo;
pub use shapes::{DwgAttribute, Shape, MAX_ABS_COORDINATE};
pub use tables::DwgLinetypeDef;
pub use text::DwgTextStyle;
pub use types::{FixedType, ObjectKind};
pub use version::DwgVersion;

pub(crate) use container::check_cancelled;
