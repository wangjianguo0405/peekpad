//! 文档模型与打开分发：识别文件格式，交给对应解析 crate，产出可渲染的 `Document`。
//!
//! 新增格式的接入方式：加一个 `peekpad-<格式>` 解析 crate，在 `Format`/`detect` 里
//! 登记扩展名与魔数，在 `Document` 加变体，并在 `open()` 里分发。

mod detect;

use std::cell::RefCell;
use std::fmt;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::rc::Rc;

pub use detect::{Format, detect};
pub use peekpad_excel as excel;
pub use peekpad_markdown as markdown;
pub use peekpad_pdf as pdf;
pub use peekpad_text as text;

use markdown::MarkdownDoc;
use pdf::PdfDoc;
use text::TextDoc;

/// 图片文档：GPUI 的 `img` 元素按路径解码，这里只预先读出尺寸用于适配窗口。
pub struct ImageDoc {
    pub path: PathBuf,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

/// HTML 文档：保留源文本，交给 gpui-component 的 TextView::html 渲染。
pub struct HtmlDoc {
    pub source: String,
}

/// 无法识别为已知格式的二进制文件：展示文件头十六进制预览。
pub struct BinaryDoc {
    pub preview: Vec<u8>,
    pub total_len: u64,
}

/// 工作簿在进程内的共享句柄：解析结果（含懒加载的版式缓存）可被多个窗口共用，
/// 所有权由 peekpad 的共享工作簿 Store 按窗口集合管理（对应 SheetLens `state.rs`）。
pub type SharedBook = Rc<RefCell<excel::Book>>;

/// 已成功解析、可交给视图渲染的文档。
pub enum Document {
    Text(TextDoc),
    Markdown(MarkdownDoc),
    Html(HtmlDoc),
    Excel(SharedBook),
    Pdf(PdfDoc),
    Image(ImageDoc),
    Binary(BinaryDoc),
}

impl Document {
    pub fn format(&self) -> Format {
        match self {
            Document::Text(_) => Format::Text,
            Document::Markdown(_) => Format::Markdown,
            Document::Html(_) => Format::Html,
            Document::Excel(_) => Format::Excel,
            Document::Pdf(_) => Format::Pdf,
            Document::Image(_) => Format::Image,
            Document::Binary(_) => Format::Binary,
        }
    }
}

#[derive(Debug)]
pub enum OpenError {
    Io(std::io::Error),
    /// 解析器已接入，但文件解析失败（损坏、加密、不支持的子特性等）。
    Parse { format: Format, message: String },
    /// 格式已识别但解析器尚未接入，或无法识别。
    Unsupported(Format),
}

impl fmt::Display for OpenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OpenError::Io(err) => write!(f, "读取文件失败：{err}"),
            OpenError::Parse { format, message } => {
                write!(f, "打开 {} 文件失败：{message}", format.label())
            }
            OpenError::Unsupported(Format::Binary) => write!(f, "无法识别的文件格式"),
            OpenError::Unsupported(format) => write!(f, "暂不支持打开 {} 文件", format.label()),
        }
    }
}

impl std::error::Error for OpenError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            OpenError::Io(err) => Some(err),
            OpenError::Parse { .. } | OpenError::Unsupported(_) => None,
        }
    }
}

impl From<std::io::Error> for OpenError {
    fn from(err: std::io::Error) -> Self {
        OpenError::Io(err)
    }
}

const BINARY_PREVIEW_BYTES: usize = 64 * 1024;

/// 读取并解析文件。先读文件头判断格式，再把读取交给对应的解析器。
pub fn open(path: &Path) -> Result<Document, OpenError> {
    let head = read_head(path, 8192)?;
    match detect(path, &head) {
        Format::Text => Ok(Document::Text(TextDoc::parse(&std::fs::read(path)?))),
        Format::Markdown => {
            let text = TextDoc::parse(&std::fs::read(path)?);
            Ok(Document::Markdown(markdown::parse(text.text())))
        }
        Format::Html => {
            let text = TextDoc::parse(&std::fs::read(path)?);
            Ok(Document::Html(HtmlDoc {
                source: text.text().to_owned(),
            }))
        }
        Format::Excel => {
            let Some(path_str) = path.to_str() else {
                return Err(invalid_path());
            };
            excel::load(path_str)
                .map(|book| Document::Excel(Rc::new(RefCell::new(book))))
                .map_err(|message| OpenError::Parse {
                    format: Format::Excel,
                    message,
                })
        }
        Format::Pdf => {
            let bytes = std::fs::read(path)?;
            PdfDoc::load(bytes)
                .map(Document::Pdf)
                .map_err(|message| OpenError::Parse {
                    format: Format::Pdf,
                    message,
                })
        }
        Format::Image => {
            let (width, height) = image_dimensions(path);
            Ok(Document::Image(ImageDoc {
                path: path.to_path_buf(),
                width,
                height,
            }))
        }
        Format::Binary => {
            let preview = read_head(path, BINARY_PREVIEW_BYTES)?;
            let total_len = std::fs::metadata(path).map(|meta| meta.len()).unwrap_or(0);
            Ok(Document::Binary(BinaryDoc { preview, total_len }))
        }
    }
}

fn invalid_path() -> OpenError {
    OpenError::Io(std::io::Error::new(
        std::io::ErrorKind::InvalidInput,
        "文件路径不是有效的 UTF-8",
    ))
}

fn image_dimensions(path: &Path) -> (Option<u32>, Option<u32>) {
    let Ok(reader) = image::ImageReader::open(path) else {
        return (None, None);
    };
    let Ok(reader) = reader.with_guessed_format() else {
        return (None, None);
    };
    match reader.into_dimensions() {
        Ok((width, height)) => (Some(width), Some(height)),
        Err(_) => (None, None),
    }
}

fn read_head(path: &Path, max: usize) -> std::io::Result<Vec<u8>> {
    let file = std::fs::File::open(path)?;
    let mut head = Vec::with_capacity(max);
    file.take(max as u64).read_to_end(&mut head)?;
    Ok(head)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn temp_file(name: &str, bytes: &[u8]) -> PathBuf {
        let path = std::env::temp_dir().join(format!("peekpad-test-{}-{name}", std::process::id()));
        std::fs::write(&path, bytes).unwrap();
        path
    }

    #[test]
    fn opens_markdown_by_extension() {
        let path = temp_file("sample.md", "# 标题\n\n正文".as_bytes());
        let doc = open(&path).unwrap();
        assert_eq!(doc.format(), Format::Markdown);
        match doc {
            Document::Markdown(md) => {
                assert_eq!(md.blocks.len(), 2);
                assert!(matches!(
                    &md.blocks[0],
                    markdown::Block::Heading { level: 1, .. }
                ));
            }
            _ => panic!("expected markdown"),
        }
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn opens_html_by_extension() {
        let path = temp_file("page.html", b"<!doctype html><h1>Hi</h1>");
        let doc = open(&path).unwrap();
        assert_eq!(doc.format(), Format::Html);
        match doc {
            Document::Html(html) => assert!(html.source.contains("<h1>Hi</h1>")),
            _ => panic!("expected html"),
        }
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn opens_text_by_content_when_extension_unknown() {
        let path = temp_file("sample.unknown", b"hello\nworld\n");
        match open(&path).unwrap() {
            Document::Text(text) => {
                assert_eq!(text.line_count(), 2);
                assert_eq!(text.line(1), Some("world"));
            }
            _ => panic!("expected text"),
        }
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn broken_excel_becomes_parse_error() {
        let path = temp_file("broken.xlsx", b"PK\x03\x04 not really a workbook");
        assert!(matches!(
            open(&path),
            Err(OpenError::Parse {
                format: Format::Excel,
                ..
            })
        ));
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn broken_pdf_becomes_parse_error() {
        let path = temp_file("broken.pdf", b"%PDF-1.7 not really a document");
        assert!(matches!(
            open(&path),
            Err(OpenError::Parse {
                format: Format::Pdf,
                ..
            })
        ));
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn opens_image_and_binary_documents() {
        let path = temp_file("pic.png", b"\x89PNG\r\n\x1a\n");
        match open(&path).unwrap() {
            Document::Image(image) => {
                assert_eq!(image.path, path);
                assert_eq!((image.width, image.height), (None, None));
            }
            _ => panic!("expected image"),
        }
        std::fs::remove_file(path).unwrap();

        let path = temp_file("data.bin", b"abc\x00def");
        match open(&path).unwrap() {
            Document::Binary(binary) => {
                assert_eq!(binary.preview, b"abc\x00def");
                assert_eq!(binary.total_len, 7);
            }
            _ => panic!("expected binary"),
        }
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn detects_known_magic_without_extension() {
        assert_eq!(detect(Path::new("blob"), b"%PDF-1.7 ..."), Format::Pdf);
        assert_eq!(
            detect(Path::new("blob"), b"\x89PNG\r\n\x1a\n...."),
            Format::Image
        );
        assert_eq!(detect(Path::new("blob"), b"\x00\x01\x02\x03"), Format::Binary);
    }
}
