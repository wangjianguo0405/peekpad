use super::*;

/// Reads a sheet's `<hyperlinks>` block, resolving each relationship to its
/// target and turning internal jumps into a sheet name plus zero-based cell.
pub fn read_hyperlinks<R: Read + Seek>(
    zip: &mut ZipArchive<R>,
    part: &str,
    sheet_xml: &str,
    sheet_name: &str,
) -> Vec<HyperlinkCell> {
    let rels = part_rels_all(zip, part);
    let mut out = Vec::new();
    let mut reader = XmlReader::from_str(sheet_xml);
    let mut inside = false;
    let mut buf = Vec::new();
    loop {
        buf.clear();
        let event = reader.read_event_into(&mut buf);
        let (element, is_start) = match &event {
            Ok(Event::Start(element)) => (element, true),
            Ok(Event::Empty(element)) => (element, false),
            Ok(Event::End(element)) => {
                if element.local_name().as_ref() == b"hyperlinks" {
                    inside = false;
                }
                continue;
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => continue,
        };
        let local = element.local_name();
        if local.as_ref() == b"hyperlinks" {
            inside = is_start;
            continue;
        }
        if !inside || local.as_ref() != b"hyperlink" {
            continue;
        }
        let Some(reference) = attr(element, b"ref") else {
            continue;
        };
        let Some(area) = parse_range(&reference) else {
            continue;
        };
        let (target, internal) = if let Some(location) = attr(element, b"location") {
            (location, true)
        } else if let Some(id) = attr(element, b"id") {
            match rels.get(&id) {
                Some(RelTarget::External(raw)) => {
                    let raw = unescape(raw);
                    let internal = raw.starts_with('#');
                    (raw, internal)
                }
                Some(RelTarget::Internal(path)) => (path.clone(), false),
                None => continue,
            }
        } else {
            continue;
        };
        let mut sheet = None;
        let mut to_row = None;
        let mut to_col = None;
        if internal {
            let location = target.strip_prefix('#').unwrap_or(&target);
            let location = percent_decode(location);
            if let Some((name, row, col)) = parse_location(&location, sheet_name) {
                sheet = Some(name);
                to_row = Some(row);
                to_col = Some(col);
            }
        }
        out.push(HyperlinkCell {
            row: area.row,
            col: area.col,
            rows: area.rows,
            cols: area.cols,
            external: !internal,
            target,
            sheet,
            to_row,
            to_col,
        });
    }
    out
}

fn unescape(value: &str) -> String {
    quick_xml::escape::unescape(value)
        .map(|value| value.into_owned())
        .unwrap_or_else(|_| value.to_owned())
}

fn percent_decode(value: &str) -> String {
    if !value.contains('%') {
        return value.to_owned();
    }
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let hex = |byte: u8| match byte {
                b'0'..=b'9' => Some(byte - b'0'),
                b'a'..=b'f' => Some(byte - b'a' + 10),
                b'A'..=b'F' => Some(byte - b'A' + 10),
                _ => None,
            };
            if let (Some(high), Some(low)) = (hex(bytes[index + 1]), hex(bytes[index + 2])) {
                out.push(high << 4 | low);
                index += 3;
                continue;
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Splits `'Sheet Name'!$A$1` / `Sheet1!A1` / `A1` into its sheet (if any)
/// and cell part. A quoted sheet name may contain `!` or a doubled `''`.
fn split_sheet_cell(location: &str) -> Option<(Option<String>, String)> {
    if let Some(rest) = location.strip_prefix('\'') {
        let mut sheet = String::new();
        let mut chars = rest.char_indices();
        while let Some((at, ch)) = chars.next() {
            if ch == '\'' {
                if rest[at + 1..].starts_with('\'') {
                    sheet.push('\'');
                    chars.next();
                } else {
                    let after = &rest[at + 1..];
                    let cell = after.strip_prefix('!')?;
                    return Some((Some(sheet), cell.trim().to_owned()));
                }
            } else {
                sheet.push(ch);
            }
        }
        None
    } else if let Some((sheet, cell)) = location.rsplit_once('!') {
        let sheet = sheet.trim();
        if sheet.is_empty() {
            None
        } else {
            Some((Some(sheet.to_owned()), cell.trim().to_owned()))
        }
    } else {
        Some((None, location.trim().to_owned()))
    }
}

fn parse_location(location: &str, current_sheet: &str) -> Option<(String, u32, u32)> {
    let (sheet, cell) = split_sheet_cell(location)?;
    let area = parse_range(&cell)?;
    Some((
        sheet.unwrap_or_else(|| current_sheet.to_owned()),
        area.row,
        area.col,
    ))
}

impl SheetLayout {
    /// The hyperlink whose rectangle covers a cell, if any.
    pub fn hyperlink_at(&self, row: u32, col: u32) -> Option<&HyperlinkCell> {
        self.hyperlinks.iter().find(|link| {
            row >= link.row
                && row < link.row.saturating_add(link.rows.max(1))
                && col >= link.col
                && col < link.col.saturating_add(link.cols.max(1))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_quoted_and_plain_sheet_locations() {
        assert_eq!(
            parse_location("'①通知表・成績系'!A4", "現在"),
            Some(("①通知表・成績系".to_owned(), 3, 0))
        );
        assert_eq!(
            parse_location("'It''s a sheet'!$B$7", "現在"),
            Some(("It's a sheet".to_owned(), 6, 1))
        );
        assert_eq!(
            parse_location("Sheet!C3", "現在"),
            Some(("Sheet".to_owned(), 2, 2))
        );
        assert_eq!(parse_location("A1", "現在"), Some(("現在".to_owned(), 0, 0)));
        assert_eq!(parse_location("not a cell", "現在"), None);
    }

    #[test]
    fn decodes_percent_escapes_in_sheet_names() {
        use std::io::{Cursor, Write};
        use zip::write::SimpleFileOptions;
        use zip::{CompressionMethod, ZipWriter};

        // Percent escapes are decoded on the hyperlink target before parse_location,
        // so exercise read_hyperlinks rather than passing an encoded string straight
        // to parse_location (which would also double-decode in production).
        let mut buffer = Cursor::new(Vec::new());
        {
            let mut zip = ZipWriter::new(&mut buffer);
            let options =
                SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
            zip.start_file("xl/worksheets/_rels/sheet1.xml.rels", options)
                .unwrap();
            zip.write_all(
                br##"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="#'a%20b'!B2" TargetMode="External"/></Relationships>"##,
            )
            .unwrap();
            zip.finish().unwrap();
        }
        buffer.set_position(0);
        let mut archive = zip::ZipArchive::new(buffer).unwrap();
        let sheet_xml = r#"<worksheet><hyperlinks><hyperlink ref="A1" location="'a%20b'!B2"/><hyperlink ref="A2" r:id="rId1"/></hyperlinks></worksheet>"#;
        let links = read_hyperlinks(&mut archive, "xl/worksheets/sheet1.xml", sheet_xml, "現在");
        assert_eq!(links.len(), 2);
        for link in &links {
            assert_eq!(link.sheet.as_deref(), Some("a b"));
            assert_eq!((link.to_row, link.to_col), (Some(1), Some(1)));
        }
    }
}
