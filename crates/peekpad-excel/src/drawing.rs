//! The shapes and pictures a sheet floats above its cells.
//!
//! Excel keeps these in a part of their own — `xl/drawings/drawingN.xml` — which
//! the sheet XML only points at by relationship id. Every shape is anchored to a
//! cell plus an offset in EMU, or to the sheet's origin, and the parser reports
//! that anchor as the file wrote it — pixels (EMU / 9525), never column widths,
//! which it could only approximate. The renderer resolves the anchor against the
//! widths it measured.

use std::collections::HashMap;

use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader as XmlReader;
use quick_xml::XmlVersion;
use serde::Serialize;

use crate::layout::{attr, num_attr, ThemeFillStyle, BLACK};

/// English Metric Units per CSS pixel: 914400 to the inch, 96 pixels to the inch.
const EMU_PER_PX: f64 = 9525.0;
/// A run with no `sz` renders at Excel's shape default, 18pt.
const DEFAULT_TEXT_PT: f64 = 18.0;
/// A line with no `w` renders at Excel's shape default, 0.75pt.
const DEFAULT_LINE_PX: f64 = 1.0;
/// Excel's own body insets, in EMU: 0.1in left and right, 0.05in top and bottom.
const DEFAULT_INSETS_EMU: [f64; 4] = [91440.0, 45720.0, 91440.0, 45720.0];

mod geometry;
mod model;
mod parse;

#[cfg(test)]
mod tests;

pub use geometry::*;
pub use model::*;
pub use parse::*;
