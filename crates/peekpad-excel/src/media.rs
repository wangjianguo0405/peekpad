//! 从 xlsx 包里读取形状引用的图片部件（对应 SheetLens commands.rs `read_media`）。

use std::collections::HashMap;
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Clone, Debug)]
pub struct MediaImage {
    pub mime: &'static str,
    pub bytes: Vec<u8>,
    /// 进程内唯一标识（克隆保持不变），供界面缓存图片转换结果。
    pub id: u64,
}

impl MediaImage {
    pub fn new(mime: &'static str, bytes: Vec<u8>) -> Self {
        static NEXT_ID: AtomicU64 = AtomicU64::new(1);
        Self {
            mime,
            bytes,
            id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
        }
    }
}

/// Where an external picture relationship (`r:link`) points.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExternalLink {
    /// A path on this machine, already resolved against the workbook's folder.
    Local(PathBuf),
    /// An `http://` or `https://` URL, left for the viewer to fetch asynchronously.
    Remote(String),
}

/// Reads linked pictures (from `r:link`) that live on the local disk, keyed by the
/// relationship's raw target string; URLs and unreadable files are skipped.
pub fn read_linked_media(workbook: &Path, links: &[String]) -> HashMap<String, MediaImage> {
    const MAX_LINKED_BYTES: u64 = 64 * 1024 * 1024;
    let mut out = HashMap::new();
    for link in links {
        if out.contains_key(link) {
            continue;
        }
        let Some(ExternalLink::Local(path)) = resolve_external_link(workbook, link) else {
            continue;
        };
        let Some(path) = find_linked_file(workbook, link, &path) else {
            continue;
        };
        let Ok(meta) = std::fs::metadata(&path) else {
            continue;
        };
        if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_LINKED_BYTES {
            continue;
        }
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        if let Some(mime) = image_mime(&bytes) {
            out.insert(link.clone(), MediaImage::new(mime, bytes));
        }
    }
    out
}

/// Relative external targets are taken from the workbook's folder; package-style
/// relative targets written against the drawing part (`xl/drawings`) are tried
/// as a second chance.
fn find_linked_file(workbook: &Path, raw_target: &str, resolved: &Path) -> Option<PathBuf> {
    if resolved.is_file() {
        return Some(resolved.to_path_buf());
    }
    let trimmed = raw_target.trim();
    let lower = trimmed.to_ascii_lowercase();
    let has_scheme = lower.starts_with("file:") || lower.contains("://");
    let absolute = Path::new(trimmed).is_absolute()
        || (trimmed.len() >= 2
            && trimmed.as_bytes()[0].is_ascii_alphabetic()
            && trimmed.as_bytes()[1] == b':')
        || trimmed.starts_with("\\\\")
        || trimmed.starts_with("//");
    if has_scheme || absolute {
        return None;
    }
    let dir = workbook.parent().unwrap_or_else(|| Path::new("."));
    let candidate = dir.join("xl").join("drawings").join(trimmed);
    candidate.is_file().then_some(candidate)
}

/// Resolves an external relationship target against the workbook's location.
pub fn resolve_external_link(workbook: &Path, target: &str) -> Option<ExternalLink> {
    let target = target.trim();
    if target.is_empty() {
        return None;
    }
    let lower = target.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return Some(ExternalLink::Remote(target.to_owned()));
    }
    if lower.starts_with("file:") {
        let rest = &target[5..];
        let decoded = percent_decode(rest);
        let normalized = decoded.replace('\\', "/");
        return parse_file_uri_path(&normalized).map(ExternalLink::Local);
    }
    // Other URL schemes are not fetched.
    if target.contains("://") {
        return None;
    }
    if is_absolute_target(target) {
        return Some(ExternalLink::Local(PathBuf::from(target)));
    }
    let dir = workbook.parent().unwrap_or_else(|| Path::new("."));
    let relative = percent_decode(target);
    Some(ExternalLink::Local(dir.join(relative)))
}

fn is_absolute_target(target: &str) -> bool {
    Path::new(target).is_absolute()
        || (target.len() >= 2
            && target.as_bytes()[0].is_ascii_alphabetic()
            && target.as_bytes()[1] == b':')
        || target.starts_with("\\\\")
        || target.starts_with("//")
}

fn parse_file_uri_path(raw: &str) -> Option<PathBuf> {
    if let Some(rest) = raw.strip_prefix("///") {
        let rest = rest.trim_start_matches('/');
        return (!rest.is_empty()).then(|| PathBuf::from(rest.replace('/', "\\")));
    }
    if let Some(rest) = raw.strip_prefix("//") {
        if let Some(local) = rest.strip_prefix("localhost/") {
            return (!local.is_empty()).then(|| PathBuf::from(local.replace('/', "\\")));
        }
        if let Some(local) = rest.strip_prefix("localhost") {
            if let Some(local) = local.strip_prefix('/') {
                return (!local.is_empty()).then(|| PathBuf::from(local.replace('/', "\\")));
            }
        }
        let unc = rest.trim_start_matches('/');
        return (!unc.is_empty()).then(|| PathBuf::from(format!("\\\\{}", unc.replace('/', "\\"))));
    }
    if let Some(rest) = raw.strip_prefix('/') {
        return (!rest.is_empty()).then(|| PathBuf::from(rest.replace('/', "\\")));
    }
    (!raw.is_empty()).then(|| PathBuf::from(raw.replace('/', "\\")))
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0usize;
    let hex = |byte: u8| -> Option<u8> {
        match byte {
            b'0'..=b'9' => Some(byte - b'0'),
            b'a'..=b'f' => Some(byte - b'a' + 10),
            b'A'..=b'F' => Some(byte - b'A' + 10),
            _ => None,
        }
    };
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            if let (Some(high), Some(low)) = (hex(bytes[index + 1]), hex(bytes[index + 2])) {
                out.push(high * 16 + low);
                index += 3;
                continue;
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn read_media(path: &Path, parts: &[String]) -> Result<HashMap<String, MediaImage>, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(BufReader::new(file)).map_err(|e| e.to_string())?;
    let mut out = HashMap::with_capacity(parts.len());
    for part in parts {
        let Ok(mut entry) = zip.by_name(part) else {
            continue;
        };
        let mut bytes = Vec::new();
        if entry.read_to_end(&mut bytes).is_ok() {
            if let Some(mime) = image_mime(&bytes) {
                out.insert(part.clone(), MediaImage::new(mime, bytes));
            }
        }
    }
    Ok(out)
}

pub fn image_mime(bytes: &[u8]) -> Option<&'static str> {
    const PNG: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    if bytes.starts_with(PNG) {
        return Some("image/png");
    }
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some("image/jpeg");
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return Some("image/gif");
    }
    if bytes.starts_with(b"BM") {
        return Some("image/bmp");
    }
    if bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
        return Some("image/webp");
    }
    if bytes.starts_with(&[0x49, 0x49, 0x2A, 0x00]) || bytes.starts_with(&[0x4D, 0x4D, 0x00, 0x2A]) {
        return Some("image/tiff");
    }
    // EMF: EMR_HEADER (type 1) with the " EMF" signature at byte 40.
    if bytes.len() >= 44 && bytes[0..4] == [1, 0, 0, 0] && &bytes[40..44] == b" EMF" {
        return Some("image/x-emf");
    }
    if is_wmf(bytes) {
        return Some("image/x-wmf");
    }
    if is_svg(bytes) {
        return Some("image/svg+xml");
    }
    None
}

fn is_wmf(bytes: &[u8]) -> bool {
    // Placeable (Aldus) WMF: 22-byte header starting with the 0x9AC6CDD7 key.
    if bytes.len() >= 22 && bytes[0..4] == [0xD7, 0xCD, 0xC6, 0x9A] {
        return true;
    }
    // Standard WMF: type 1 (memory) or 2 (disk), header size 9 words.
    if bytes.len() >= 18
        && matches!(u16::from_le_bytes([bytes[0], bytes[1]]), 1 | 2)
        && u16::from_le_bytes([bytes[2], bytes[3]]) == 9
    {
        let version = u16::from_le_bytes([bytes[4], bytes[5]]);
        return matches!(version, 0x0100 | 0x0300 | 0x0400);
    }
    false
}

fn is_svg(bytes: &[u8]) -> bool {
    let head = &bytes[..bytes.len().min(2048)];
    let text = head.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(head);
    let Some(at) = text.iter().position(|byte| !byte.is_ascii_whitespace()) else {
        return false;
    };
    let text = &text[at..];
    text.starts_with(b"<svg")
        || (text.starts_with(b"<?xml") && text.windows(4).any(|window| window == b"<svg"))
}

pub fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let group = (u32::from(chunk[0]) << 16)
            | (u32::from(chunk.get(1).copied().unwrap_or(0)) << 8)
            | u32::from(chunk.get(2).copied().unwrap_or(0));
        let digit = |shift: u32| ALPHABET[(group >> shift) as usize & 63] as char;
        out.push(digit(18));
        out.push(digit(12));
        out.push(if chunk.len() > 1 { digit(6) } else { '=' });
        out.push(if chunk.len() > 2 { digit(0) } else { '=' });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_pads_tails_and_mime_sniffs_first_bytes() {
        assert_eq!(base64(b"a"), "YQ==");
        assert_eq!(base64(b"ab"), "YWI=");
        assert_eq!(base64(b"abc"), "YWJj");
        assert_eq!(image_mime(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]), Some("image/png"));
        assert_eq!(image_mime(b"  <svg></svg>"), Some("image/svg+xml"));
        assert_eq!(image_mime(b"not an image"), None);
    }

    #[test]
    fn sniffs_metafile_headers() {
        let mut emf = vec![0u8; 44];
        emf[0..4].copy_from_slice(&[1, 0, 0, 0]);
        emf[40..44].copy_from_slice(b" EMF");
        assert_eq!(image_mime(&emf), Some("image/x-emf"));

        let mut placeable_wmf = vec![0u8; 22];
        placeable_wmf[0..4].copy_from_slice(&[0xD7, 0xCD, 0xC6, 0x9A]);
        assert_eq!(image_mime(&placeable_wmf), Some("image/x-wmf"));

        let mut standard_wmf = vec![0u8; 18];
        standard_wmf[0..2].copy_from_slice(&1u16.to_le_bytes());
        standard_wmf[2..4].copy_from_slice(&9u16.to_le_bytes());
        standard_wmf[4..6].copy_from_slice(&0x0300u16.to_le_bytes());
        assert_eq!(image_mime(&standard_wmf), Some("image/x-wmf"));

        let mut not_wmf = vec![0u8; 22];
        not_wmf[0] = 3;
        assert_eq!(image_mime(&not_wmf), None);
    }

    #[test]
    fn resolves_external_link_targets() {
        let book = Path::new(r"C:\work\books\demo.xlsx");
        assert_eq!(
            resolve_external_link(book, "https://example.com/a.png"),
            Some(ExternalLink::Remote("https://example.com/a.png".to_owned()))
        );
        assert_eq!(
            resolve_external_link(book, "file:///C:/Users/me/Pic.png"),
            Some(ExternalLink::Local(PathBuf::from(r"C:\Users\me\Pic.png")))
        );
        assert_eq!(
            resolve_external_link(book, "file:///C:/Users/a%20b/pic.png"),
            Some(ExternalLink::Local(PathBuf::from(r"C:\Users\a b\pic.png")))
        );
        assert_eq!(
            resolve_external_link(book, r"file:///C:\dir\pic.png"),
            Some(ExternalLink::Local(PathBuf::from(r"C:\dir\pic.png")))
        );
        assert_eq!(
            resolve_external_link(book, "file://localhost/C:/dir/pic.png"),
            Some(ExternalLink::Local(PathBuf::from(r"C:\dir\pic.png")))
        );
        assert_eq!(
            resolve_external_link(book, "file://server/share/pic.png"),
            Some(ExternalLink::Local(PathBuf::from(r"\\server\share\pic.png")))
        );
        assert_eq!(
            resolve_external_link(book, r"..\img\pic.png"),
            Some(ExternalLink::Local(PathBuf::from(r"C:\work\books\..\img\pic.png")))
        );
        assert_eq!(
            resolve_external_link(book, r"D:\img\pic.png"),
            Some(ExternalLink::Local(PathBuf::from(r"D:\img\pic.png")))
        );
        assert_eq!(resolve_external_link(book, "ftp://host/a.png"), None);
        assert_eq!(resolve_external_link(book, "   "), None);
    }

    #[test]
    fn reads_local_linked_images_and_skips_remote_or_missing() {
        let dir = std::env::temp_dir().join(format!("peekpad-linked-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let book = dir.join("book.xlsx");
        std::fs::write(&book, b"").unwrap();
        let png = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0];
        std::fs::write(dir.join("pic.png"), png).unwrap();
        let found = read_linked_media(
            &book,
            &[
                "pic.png".to_owned(),
                "missing.png".to_owned(),
                "https://example.com/a.png".to_owned(),
            ],
        );
        assert_eq!(found.keys().collect::<Vec<_>>(), vec!["pic.png"]);
        assert_eq!(found["pic.png"].mime, "image/png");
        assert_eq!(found["pic.png"].bytes, png);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
