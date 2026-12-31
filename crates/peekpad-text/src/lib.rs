//! 纯文本解析：字节流 → 编码检测与解码 → 行索引，视图按行取用，便于虚拟化渲染。

use encoding_rs::{Encoding, UTF_16BE, UTF_16LE, UTF_8};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextEncoding {
    Utf8,
    Utf16Le,
    Utf16Be,
    /// 由 chardetng 猜测的遗留编码（Shift_JIS、GBK、Windows-1252 等）。
    Legacy(&'static Encoding),
}

impl TextEncoding {
    pub fn name(self) -> &'static str {
        match self {
            TextEncoding::Utf8 => "UTF-8",
            TextEncoding::Utf16Le => "UTF-16LE",
            TextEncoding::Utf16Be => "UTF-16BE",
            TextEncoding::Legacy(encoding) => encoding.name(),
        }
    }
}

pub struct TextDoc {
    text: String,
    encoding: TextEncoding,
    /// 每行在 `text` 里的字节范围，不含换行符。
    lines: Vec<(usize, usize)>,
}

impl TextDoc {
    /// 解码并切行；`\n`、`\r\n`、`\r` 都算换行。
    pub fn parse(bytes: &[u8]) -> Self {
        let (text, encoding) = decode(bytes);
        let lines = line_ranges(&text);
        Self {
            text,
            encoding,
            lines,
        }
    }

    pub fn encoding(&self) -> TextEncoding {
        self.encoding
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn line_count(&self) -> usize {
        self.lines.len()
    }

    pub fn line(&self, index: usize) -> Option<&str> {
        let &(start, end) = self.lines.get(index)?;
        Some(&self.text[start..end])
    }
}

fn decode(bytes: &[u8]) -> (String, TextEncoding) {
    if let Some((encoding, bom_len)) = Encoding::for_bom(bytes) {
        let (text, _) = encoding.decode_without_bom_handling(&bytes[bom_len..]);
        let encoding = if encoding == UTF_8 {
            TextEncoding::Utf8
        } else if encoding == UTF_16LE {
            TextEncoding::Utf16Le
        } else if encoding == UTF_16BE {
            TextEncoding::Utf16Be
        } else {
            TextEncoding::Legacy(encoding)
        };
        return (text.into_owned(), encoding);
    }
    if let Ok(text) = std::str::from_utf8(bytes) {
        return (text.to_owned(), TextEncoding::Utf8);
    }
    let mut detector =
        chardetng::EncodingDetector::new(chardetng::Iso2022JpDetection::Allow);
    detector.feed(bytes, true);
    let encoding = detector.guess(None, chardetng::Utf8Detection::Allow);
    let (text, _) = encoding.decode_without_bom_handling(bytes);
    let encoding = if encoding == UTF_8 {
        TextEncoding::Utf8
    } else {
        TextEncoding::Legacy(encoding)
    };
    (text.into_owned(), encoding)
}

fn line_ranges(text: &str) -> Vec<(usize, usize)> {
    let bytes = text.as_bytes();
    let mut lines = Vec::new();
    let mut start = 0;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\r' | b'\n' => {
                lines.push((start, i));
                i += if bytes[i] == b'\r' && bytes.get(i + 1) == Some(&b'\n') {
                    2
                } else {
                    1
                };
                start = i;
            }
            _ => i += 1,
        }
    }
    if start < bytes.len() || lines.is_empty() {
        lines.push((start, bytes.len()));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(doc: &TextDoc) -> Vec<&str> {
        (0..doc.line_count()).map(|i| doc.line(i).unwrap()).collect()
    }

    #[test]
    fn splits_all_newline_styles() {
        let doc = TextDoc::parse(b"a\r\nb\nc\rd");
        assert_eq!(lines(&doc), ["a", "b", "c", "d"]);
    }

    #[test]
    fn trailing_newline_does_not_add_line() {
        let doc = TextDoc::parse(b"a\n\n");
        assert_eq!(doc.line_count(), 2);
        assert_eq!(doc.line(0), Some("a"));
        assert_eq!(doc.line(1), Some(""));
        assert_eq!(doc.line(2), None);
    }

    #[test]
    fn empty_input_is_one_empty_line() {
        let doc = TextDoc::parse(b"");
        assert_eq!(doc.line_count(), 1);
        assert_eq!(doc.line(0), Some(""));
    }

    #[test]
    fn strips_utf8_bom() {
        let doc = TextDoc::parse(b"\xEF\xBB\xBFhello");
        assert_eq!(doc.encoding(), TextEncoding::Utf8);
        assert_eq!(doc.text(), "hello");
    }

    #[test]
    fn decodes_utf16le_with_bom() {
        let doc = TextDoc::parse(&[0xFF, 0xFE, b'h', 0, b'i', 0]);
        assert_eq!(doc.encoding(), TextEncoding::Utf16Le);
        assert_eq!(doc.text(), "hi");
    }

    #[test]
    fn detects_shift_jis() {
        let source = "日本語のテキストファイルです。文字化けせずに表示できることを確認します。";
        let (bytes, _, had_errors) = encoding_rs::SHIFT_JIS.encode(source);
        assert!(!had_errors);
        let doc = TextDoc::parse(&bytes);
        assert_eq!(doc.encoding().name(), "Shift_JIS");
        assert_eq!(doc.text(), source);
    }
}
