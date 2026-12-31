use std::path::Path;

/// 文件格式（按扩展名和文件头识别）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Text,
    Markdown,
    Html,
    Excel,
    Pdf,
    Image,
    /// 既不是可识别的文本，也没有已知魔数。
    Binary,
}

impl Format {
    pub fn label(self) -> &'static str {
        match self {
            Format::Text => "纯文本",
            Format::Markdown => "Markdown",
            Format::Html => "HTML",
            Format::Excel => "Excel",
            Format::Pdf => "PDF",
            Format::Image => "图片",
            Format::Binary => "二进制",
        }
    }
}

/// 先看扩展名；扩展名不认识时再看文件头魔数，最后用文本启发式兜底。
/// `bytes` 只需文件开头的一小段（`open()` 传的是前 8KB）。
pub fn detect(path: &Path, bytes: &[u8]) -> Format {
    if let Some(format) = from_extension(path) {
        return format;
    }
    from_magic(bytes).unwrap_or_else(|| {
        if looks_text(bytes) {
            Format::Text
        } else {
            Format::Binary
        }
    })
}

fn from_extension(path: &Path) -> Option<Format> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "xlsx" | "xlsm" | "xlsb" | "xls" | "ods" => Some(Format::Excel),
        "pdf" => Some(Format::Pdf),
        "md" | "markdown" | "mdown" | "mkd" | "mkdn" => Some(Format::Markdown),
        "html" | "htm" | "xhtml" => Some(Format::Html),
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "ico" | "tif" | "tiff" | "avif" | "svg" => {
            Some(Format::Image)
        }
        _ => None,
    }
}

fn from_magic(bytes: &[u8]) -> Option<Format> {
    if bytes.starts_with(b"%PDF-") {
        return Some(Format::Pdf);
    }
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n")
        || bytes.starts_with(b"\xFF\xD8\xFF")
        || bytes.starts_with(b"GIF87a")
        || bytes.starts_with(b"GIF89a")
        || (bytes.len() >= 14 && bytes.starts_with(b"BM"))
        || (bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP")
    {
        return Some(Format::Image);
    }
    // OLE 复合文档：xls / xlsb 等
    if bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]) {
        return Some(Format::Excel);
    }
    None
}

fn looks_text(bytes: &[u8]) -> bool {
    if bytes.is_empty() {
        return true;
    }
    // 带 BOM 的 UTF-16 按文本处理
    if bytes.starts_with(&[0xFF, 0xFE]) || bytes.starts_with(&[0xFE, 0xFF]) {
        return true;
    }
    let sample_len = bytes.len().min(8192);
    !bytes[..sample_len].contains(&0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extension_wins() {
        let path = Path::new("a.XLSX");
        assert_eq!(detect(path, b""), Format::Excel);
        let path = Path::new("readme.md");
        assert_eq!(detect(path, b"plain"), Format::Markdown);
        let path = Path::new("page.HTML");
        assert_eq!(detect(path, b"plain"), Format::Html);
        let path = Path::new("photo.JPG");
        assert_eq!(detect(path, b""), Format::Image);
    }

    #[test]
    fn text_and_binary_fallback() {
        assert_eq!(detect(Path::new("notes.txt"), b"hello"), Format::Text);
        assert_eq!(detect(Path::new("data.bin"), b"abc\x00def"), Format::Binary);
        assert_eq!(detect(Path::new("empty"), b""), Format::Text);
    }
}
