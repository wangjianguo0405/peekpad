use super::*;

/// Reads the sheet's drawing part, if it has one, and hangs its shapes on the
/// layout.
///
/// Every failure here is silent on purpose: a sheet whose shapes cannot be read
/// still shows its cells, and the cells are the part that matters.
pub fn read_drawings<R: Read + Seek>(zip: &mut ZipArchive<R>, cache: &Cache, part: &str, layout: &mut SheetLayout) {
    let Some(rel) = layout.drawing_rel.take() else {
        return;
    };
    let Some(drawing_part) = part_rels(zip, part).remove(&rel) else {
        return;
    };
    let Ok(xml) = read_entry(zip, &drawing_part) else {
        return;
    };

    // The shapes themselves carry only what the file anchors them by; this grid
    // is used solely below to stretch the sheet's extent over them, so its
    // approximate column widths never reach anything that is drawn.
    let col_widths_px: HashMap<u32, f64> = layout
        .col_widths_chars
        .iter()
        .map(|(col, chars)| (*col, chars_to_px(*chars)))
        .collect();
    let grid = drawing::Grid::new(
        layout.cols,
        &col_widths_px,
        chars_to_px(layout.default_col_width_chars),
        layout.rows,
        &layout.row_heights_px,
        layout.default_row_height_px,
    );
    let mut shapes = drawing::parse_with_theme(
        &xml,
        &cache.theme,
        &cache.ln_widths,
        &cache.theme_fills,
        &cache.theme_fonts,
    );

    // A picture names its image by relationship id; resolve them all in one read.
    // `r:embed` points at a part inside the package; `r:link` may point outside it.
    let rels = part_rels_all(zip, &drawing_part);
    for shape in &mut shapes {
        if let Some(rel) = shape.media.take() {
            shape.media = match rels.get(&rel) {
                Some(RelTarget::Internal(target)) => Some(target.clone()),
                _ => None,
            };
        }
        if let Some(rel) = shape.link.take() {
            shape.link = match rels.get(&rel) {
                Some(RelTarget::External(target)) => Some(target.clone()),
                Some(RelTarget::Internal(target)) => {
                    if shape.media.is_none() {
                        shape.media = Some(target.clone());
                    }
                    None
                }
                None => None,
            };
        }
    }

    // A shape can be anchored past the used range — a brace drawn below the last
    // row, say — and Excel scrolls to it, so the grid has to reach that far too.
    for shape in &shapes {
        let (to_col, to_row) = grid.reach(&shape.anchor);
        layout.cols = layout.cols.max(to_col + 1);
        layout.rows = layout.rows.max(to_row + 1);
    }
    layout.cols = layout.cols.min(MAX_SHEET_COLS);
    layout.rows = layout.rows.min(MAX_SHEET_ROWS);
    layout.drawings = shapes;
}

/// A relationship target: a part inside the package, or an external path/URL.
pub enum RelTarget {
    Internal(String),
    External(String),
}

/// Every relationship a part declares, with external targets left raw.
pub fn part_rels_all<R: Read + Seek>(
    zip: &mut ZipArchive<R>,
    part: &str,
) -> HashMap<String, RelTarget> {
    let Some((dir, base)) = part.rsplit_once('/') else {
        return HashMap::new();
    };
    let Ok(rels) = read_entry(zip, &format!("{dir}/_rels/{base}.rels")) else {
        return HashMap::new();
    };
    scan(&rels, b"Relationship")
        .into_iter()
        .filter_map(|element| {
            let id = element.get("id")?.clone();
            let raw = element.get("target")?;
            let external = element
                .get("targetmode")
                .is_some_and(|mode| mode.eq_ignore_ascii_case("External"));
            let target = if external {
                RelTarget::External(raw.clone())
            } else {
                RelTarget::Internal(resolve_target(dir, raw))
            };
            Some((id, target))
        })
        .collect()
}

/// Every relationship a part declares, as `r:id` -> the target's part name.
pub fn part_rels<R: Read + Seek>(zip: &mut ZipArchive<R>, part: &str) -> HashMap<String, String> {
    part_rels_all(zip, part)
        .into_iter()
        .filter_map(|(id, target)| match target {
            RelTarget::Internal(path) => Some((id, path)),
            RelTarget::External(_) => None,
        })
        .collect()
}

/// Resolves a relationship target against the folder its part lives in, so
/// `../drawings/drawing1.xml` from `xl/worksheets` is `xl/drawings/drawing1.xml`.
pub fn resolve_target(dir: &str, target: &str) -> String {
    let mut parts: Vec<&str> = if target.starts_with('/') {
        Vec::new()
    } else {
        dir.split('/').collect()
    };
    for segment in target.trim_start_matches('/').split('/') {
        match segment {
            ".." => {
                parts.pop();
            }
            "" | "." => {}
            other => parts.push(other),
        }
    }
    parts.join("/")
}

/// The character an entity reference stands for.
///
/// quick-xml hands `&lt;` back as its own event rather than as part of the text
/// around it, so a parser that reads only `Event::Text` drops it silently — which
/// is how `<>` inside a label came out as nothing at all, and with it every
/// coloured run keyed by that label.
pub fn entity_text(reference: &BytesRef) -> Option<char> {
    if let Ok(Some(ch)) = reference.resolve_char_ref() {
        return Some(ch);
    }
    match reference.decode().ok()?.as_ref() {
        "lt" => Some('<'),
        "gt" => Some('>'),
        "amp" => Some('&'),
        "apos" => Some('\''),
        "quot" => Some('"'),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Write};
    use zip::write::SimpleFileOptions;
    use zip::{CompressionMethod, ZipWriter};

    #[test]
    fn keeps_external_image_targets_raw_and_resolves_internal_parts() {
        let mut buffer = Cursor::new(Vec::new());
        {
            let mut zip = ZipWriter::new(&mut buffer);
            let options =
                SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
            zip.start_file("xl/drawings/_rels/drawing1.xml.rels", options)
                .unwrap();
            zip.write_all(
                br#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="img" Target="../media/image1.png"/><Relationship Id="rId2" Type="img" Target="file:///C:/pics/a.png" TargetMode="External"/></Relationships>"#,
            )
            .unwrap();
            zip.finish().unwrap();
        }
        buffer.set_position(0);
        let mut archive = zip::ZipArchive::new(buffer).unwrap();
        let all = part_rels_all(&mut archive, "xl/drawings/drawing1.xml");
        assert!(matches!(
            all.get("rId1"),
            Some(RelTarget::Internal(path)) if path == "xl/media/image1.png"
        ));
        assert!(matches!(
            all.get("rId2"),
            Some(RelTarget::External(target)) if target == "file:///C:/pics/a.png"
        ));
        let internal = part_rels(&mut archive, "xl/drawings/drawing1.xml");
        assert_eq!(
            internal.get("rId1").map(String::as_str),
            Some("xl/media/image1.png")
        );
        assert!(!internal.contains_key("rId2"));
    }
}
