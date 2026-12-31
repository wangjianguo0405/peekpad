//! Markdown 解析：pulldown-cmark 事件流 → 块/行内两级模型，供视图排版渲染。

use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};

pub use pulldown_cmark::Alignment;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct MarkdownDoc {
    pub blocks: Vec<Block>,
    /// 解析用的原始 Markdown 源文本（gpui-component 的 TextView 直接按源文本渲染）。
    pub source: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    Heading {
        level: u8,
        content: Vec<Inline>,
    },
    Paragraph(Vec<Inline>),
    CodeBlock {
        lang: Option<String>,
        text: String,
    },
    Quote(Vec<Block>),
    List {
        ordered: bool,
        start: u64,
        items: Vec<Vec<Block>>,
    },
    Table {
        alignments: Vec<Alignment>,
        header: Vec<Vec<Inline>>,
        rows: Vec<Vec<Vec<Inline>>>,
    },
    Html(String),
    Rule,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Inline {
    Text(String),
    Code(String),
    Strong(Vec<Inline>),
    Emphasis(Vec<Inline>),
    Strike(Vec<Inline>),
    Link {
        content: Vec<Inline>,
        url: String,
    },
    Image {
        alt: String,
        url: String,
    },
    Task(bool),
    SoftBreak,
    HardBreak,
}

pub fn parse(source: &str) -> MarkdownDoc {
    let options =
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    let events: Vec<Event<'static>> = Parser::new_ext(source, options)
        .map(Event::into_static)
        .collect();
    let mut pos = 0;
    MarkdownDoc {
        blocks: parse_blocks(&events, &mut pos, false),
        source: source.to_owned(),
    }
}

/// `nested` 为 true 时（BlockQuote、列表项等容器内部），遇到配对的 `End` 消费后返回。
fn parse_blocks(events: &[Event<'static>], pos: &mut usize, nested: bool) -> Vec<Block> {
    let mut blocks = Vec::new();
    while *pos < events.len() {
        match &events[*pos] {
            Event::End(_) => {
                *pos += 1;
                if nested {
                    break;
                }
            }
            Event::Rule => {
                blocks.push(Block::Rule);
                *pos += 1;
            }
            Event::Html(html) | Event::InlineHtml(html) => {
                push_html(&mut blocks, html);
                *pos += 1;
            }
            Event::Start(Tag::Paragraph) => {
                *pos += 1;
                let content = parse_inlines(events, pos);
                blocks.push(Block::Paragraph(content));
            }
            Event::Start(Tag::Heading { level, .. }) => {
                let level = heading_level(*level);
                *pos += 1;
                let content = parse_inlines(events, pos);
                blocks.push(Block::Heading { level, content });
            }
            Event::Start(Tag::CodeBlock(kind)) => {
                let lang = match kind {
                    CodeBlockKind::Fenced(info) => info
                        .split_whitespace()
                        .next()
                        .map(str::to_owned)
                        .filter(|s| !s.is_empty()),
                    CodeBlockKind::Indented => None,
                };
                *pos += 1;
                let mut text = String::new();
                while *pos < events.len() {
                    match &events[*pos] {
                        Event::End(_) => {
                            *pos += 1;
                            break;
                        }
                        Event::Text(t) => {
                            text.push_str(t);
                            *pos += 1;
                        }
                        _ => *pos += 1,
                    }
                }
                blocks.push(Block::CodeBlock { lang, text });
            }
            Event::Start(Tag::BlockQuote(_)) => {
                *pos += 1;
                let inner = parse_blocks(events, pos, true);
                blocks.push(Block::Quote(inner));
            }
            Event::Start(Tag::List(start)) => {
                let start = *start;
                *pos += 1;
                blocks.push(parse_list(events, pos, start));
            }
            Event::Start(Tag::Table(alignments)) => {
                let alignments = alignments.clone();
                *pos += 1;
                blocks.push(parse_table(events, pos, alignments));
            }
            Event::Start(Tag::HtmlBlock) => {
                *pos += 1;
                let mut html = String::new();
                while *pos < events.len() {
                    match &events[*pos] {
                        Event::End(_) => {
                            *pos += 1;
                            break;
                        }
                        Event::Html(h) | Event::Text(h) => {
                            html.push_str(h);
                            *pos += 1;
                        }
                        _ => *pos += 1,
                    }
                }
                push_html(&mut blocks, &html);
            }
            // 紧凑列表项里的行内内容不包 Paragraph，以及任何出现在块级的行内标签，
            // 都聚合成隐式段落交给行内解析器（它不会消费当前事件）。
            _ => {
                let before = *pos;
                let content = parse_inlines_loose(events, pos);
                if *pos == before {
                    *pos += 1;
                }
                if !content.is_empty() {
                    blocks.push(Block::Paragraph(content));
                }
            }
        }
    }
    blocks
}

fn parse_list(events: &[Event<'static>], pos: &mut usize, start: Option<u64>) -> Block {
    let mut items = Vec::new();
    while *pos < events.len() {
        match &events[*pos] {
            Event::Start(Tag::Item) => {
                *pos += 1;
                items.push(parse_blocks(events, pos, true));
            }
            Event::End(_) => {
                *pos += 1;
                break;
            }
            _ => *pos += 1,
        }
    }
    Block::List {
        ordered: start.is_some(),
        start: start.unwrap_or(1),
        items,
    }
}

fn parse_table(events: &[Event<'static>], pos: &mut usize, alignments: Vec<Alignment>) -> Block {
    let mut header = Vec::new();
    let mut rows = Vec::new();
    let mut current_row: Vec<Vec<Inline>> = Vec::new();
    while *pos < events.len() {
        match &events[*pos] {
            Event::Start(Tag::TableHead) | Event::Start(Tag::TableRow) => {
                current_row.clear();
                *pos += 1;
            }
            Event::Start(Tag::TableCell) => {
                *pos += 1;
                current_row.push(parse_inlines(events, pos));
            }
            Event::End(TagEnd::TableHead) => {
                header = std::mem::take(&mut current_row);
                *pos += 1;
            }
            Event::End(TagEnd::TableRow) => {
                rows.push(std::mem::take(&mut current_row));
                *pos += 1;
            }
            Event::End(TagEnd::Table) => {
                *pos += 1;
                break;
            }
            _ => *pos += 1,
        }
    }
    Block::Table {
        alignments,
        header,
        rows,
    }
}

fn parse_inlines(events: &[Event<'static>], pos: &mut usize) -> Vec<Inline> {
    collect_inlines(events, pos, false)
}

fn parse_inlines_loose(events: &[Event<'static>], pos: &mut usize) -> Vec<Inline> {
    collect_inlines(events, pos, true)
}

/// `loose` 为 true 时，遇到 `End` 或块级 `Start` 不消费直接返回（隐式段落的边界）。
fn collect_inlines(events: &[Event<'static>], pos: &mut usize, loose: bool) -> Vec<Inline> {
    let mut out = Vec::new();
    while *pos < events.len() {
        match &events[*pos] {
            Event::End(_) => {
                if loose {
                    break;
                }
                *pos += 1;
                break;
            }
            Event::Start(tag) => {
                if loose && is_block_tag(tag) {
                    break;
                }
                *pos += 1;
                match tag {
                    Tag::Emphasis => out.push(Inline::Emphasis(parse_inlines(events, pos))),
                    Tag::Strong => out.push(Inline::Strong(parse_inlines(events, pos))),
                    Tag::Strikethrough => out.push(Inline::Strike(parse_inlines(events, pos))),
                    Tag::Link { dest_url, .. } => {
                        let url = dest_url.to_string();
                        let content = parse_inlines(events, pos);
                        out.push(Inline::Link { content, url });
                    }
                    Tag::Image { dest_url, .. } => {
                        let url = dest_url.to_string();
                        let content = parse_inlines(events, pos);
                        out.push(Inline::Image {
                            alt: plain_text(&content),
                            url,
                        });
                    }
                    _ => skip_to_end(events, pos, 1),
                }
            }
            Event::Text(t) => {
                push_text(&mut out, t);
                *pos += 1;
            }
            Event::Code(code) => {
                out.push(Inline::Code(code.to_string()));
                *pos += 1;
            }
            Event::Html(html) | Event::InlineHtml(html) => {
                push_text(&mut out, html);
                *pos += 1;
            }
            Event::SoftBreak => {
                out.push(Inline::SoftBreak);
                *pos += 1;
            }
            Event::HardBreak => {
                out.push(Inline::HardBreak);
                *pos += 1;
            }
            Event::TaskListMarker(checked) => {
                out.push(Inline::Task(*checked));
                *pos += 1;
            }
            _ => *pos += 1,
        }
    }
    out
}

fn is_block_tag(tag: &Tag) -> bool {
    matches!(
        tag,
        Tag::Paragraph
            | Tag::Heading { .. }
            | Tag::CodeBlock(_)
            | Tag::HtmlBlock
            | Tag::List(_)
            | Tag::Item
            | Tag::FootnoteDefinition(_)
            | Tag::Table(_)
            | Tag::TableHead
            | Tag::TableRow
            | Tag::TableCell
            | Tag::BlockQuote(_)
    )
}

/// 跳过已消费 `Start` 的标签体，直到配对的 `End` 也被消费。
fn skip_to_end(events: &[Event<'static>], pos: &mut usize, mut depth: usize) {
    while *pos < events.len() && depth > 0 {
        match &events[*pos] {
            Event::Start(_) => depth += 1,
            Event::End(_) => depth -= 1,
            _ => {}
        }
        *pos += 1;
    }
}

fn push_text(out: &mut Vec<Inline>, text: &str) {
    if text.is_empty() {
        return;
    }
    if let Some(Inline::Text(prev)) = out.last_mut() {
        prev.push_str(text);
    } else {
        out.push(Inline::Text(text.to_owned()));
    }
}

fn push_html(blocks: &mut Vec<Block>, html: &str) {
    if let Some(Block::Html(prev)) = blocks.last_mut() {
        prev.push_str(html);
    } else {
        blocks.push(Block::Html(html.to_owned()));
    }
}

fn plain_text(inlines: &[Inline]) -> String {
    let mut out = String::new();
    for inline in inlines {
        match inline {
            Inline::Text(t) | Inline::Code(t) => out.push_str(t),
            Inline::Strong(c) | Inline::Emphasis(c) | Inline::Strike(c) => {
                out.push_str(&plain_text(c))
            }
            Inline::Link { content, .. } => out.push_str(&plain_text(content)),
            Inline::Image { alt, .. } => out.push_str(alt),
            Inline::Task(_) | Inline::SoftBreak | Inline::HardBreak => {}
        }
    }
    out
}

fn heading_level(level: HeadingLevel) -> u8 {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(s: &str) -> Inline {
        Inline::Text(s.to_owned())
    }

    fn paragraph(s: &str) -> Block {
        Block::Paragraph(vec![text(s)])
    }

    #[test]
    fn empty_source_has_no_blocks() {
        assert!(parse("").blocks.is_empty());
    }

    #[test]
    fn headings_carry_level() {
        let doc = parse("# 标题\n\n### 三级");
        assert_eq!(
            doc.blocks,
            vec![
                Block::Heading {
                    level: 1,
                    content: vec![text("标题")]
                },
                Block::Heading {
                    level: 3,
                    content: vec![text("三级")]
                },
            ]
        );
    }

    #[test]
    fn inline_styles_links_and_breaks() {
        let doc = parse("a **b** *c* ~~d~~ `e` [f](https://example.com)  \ng");
        let Block::Paragraph(content) = &doc.blocks[0] else {
            panic!("expected paragraph");
        };
        assert_eq!(content[0], text("a "));
        assert_eq!(content[1], Inline::Strong(vec![text("b")]));
        assert!(matches!(&content[2], Inline::Text(t) if t == " "));
        assert_eq!(content[3], Inline::Emphasis(vec![text("c")]));
        assert!(content.iter().any(|i| *i == Inline::Strike(vec![text("d")])));
        assert!(content.contains(&Inline::Code("e".into())));
        assert!(content.contains(&Inline::Link {
            content: vec![text("f")],
            url: "https://example.com".into(),
        }));
        assert!(content.contains(&Inline::HardBreak));
    }

    #[test]
    fn soft_break_is_kept() {
        let doc = parse("line one\nline two");
        assert_eq!(
            doc.blocks,
            vec![Block::Paragraph(vec![
                text("line one"),
                Inline::SoftBreak,
                text("line two"),
            ])]
        );
    }

    #[test]
    fn image_keeps_alt_and_url() {
        let doc = parse("![替代文字](pic.png)");
        assert_eq!(
            doc.blocks,
            vec![Block::Paragraph(vec![Inline::Image {
                alt: "替代文字".into(),
                url: "pic.png".into(),
            }])]
        );
    }

    #[test]
    fn fenced_code_block_keeps_lang_and_text() {
        let doc = parse("```rust\nfn main() {}\n```");
        assert_eq!(
            doc.blocks,
            vec![Block::CodeBlock {
                lang: Some("rust".into()),
                text: "fn main() {}\n".into(),
            }]
        );
    }

    #[test]
    fn tight_and_ordered_lists() {
        let doc = parse("- one\n- two\n");
        assert_eq!(
            doc.blocks,
            vec![Block::List {
                ordered: false,
                start: 1,
                items: vec![vec![paragraph("one")], vec![paragraph("two")]],
            }]
        );

        let doc = parse("3. a\n4. b");
        assert_eq!(
            doc.blocks,
            vec![Block::List {
                ordered: true,
                start: 3,
                items: vec![vec![paragraph("a")], vec![paragraph("b")]],
            }]
        );
    }

    #[test]
    fn nested_list_stays_inside_its_item() {
        let doc = parse("- a\n  - b\n- c");
        let Block::List { items, .. } = &doc.blocks[0] else {
            panic!("expected list");
        };
        assert_eq!(items.len(), 2);
        assert_eq!(items[0][0], paragraph("a"));
        assert_eq!(
            items[0][1],
            Block::List {
                ordered: false,
                start: 1,
                items: vec![vec![paragraph("b")]],
            }
        );
        assert_eq!(items[1], vec![paragraph("c")]);
    }

    #[test]
    fn task_list_markers_are_kept() {
        let doc = parse("- [x] done\n- [ ] todo");
        let Block::List { items, .. } = &doc.blocks[0] else {
            panic!("expected list");
        };
        assert!(matches!(&items[0][0], Block::Paragraph(c) if c.contains(&Inline::Task(true))));
        assert!(matches!(&items[1][0], Block::Paragraph(c) if c.contains(&Inline::Task(false))));
    }

    #[test]
    fn table_keeps_alignments_header_and_rows() {
        let doc = parse("| 左 | 右 |\n|:--|--:|\n| 1 | 2 |\n| 3 | 4 |");
        assert_eq!(
            doc.blocks,
            vec![Block::Table {
                alignments: vec![Alignment::Left, Alignment::Right],
                header: vec![vec![text("左")], vec![text("右")]],
                rows: vec![
                    vec![vec![text("1")], vec![text("2")]],
                    vec![vec![text("3")], vec![text("4")]],
                ],
            }]
        );
    }

    #[test]
    fn blockquote_contains_nested_blocks() {
        let doc = parse("> 引用\n>\n> 第二段");
        assert_eq!(
            doc.blocks,
            vec![Block::Quote(vec![paragraph("引用"), paragraph("第二段")])]
        );
    }

    #[test]
    fn rule_and_html_block() {
        let doc = parse("---\n\n<div>\nhi\n</div>");
        assert_eq!(doc.blocks[0], Block::Rule);
        assert!(matches!(&doc.blocks[1], Block::Html(h) if h.contains("<div>")));
    }
}
