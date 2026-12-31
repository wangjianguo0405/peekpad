# Peekpad Markdown 渲染样例

这是一份用于检查 Peekpad Markdown 视图排版效果的合成文档，覆盖标题、段落、列表、引用、代码块、表格、链接、图片、删除线与分隔线等常见语法，同时混排中文、English 和日本語，方便观察字宽、换行、行距与滚动。

> 本文内容均为示例文本，不对应任何真实文件、项目或数据。

## 目录

1. 标题层级
2. 段落与换行
3. 强调与行内样式
4. 列表
5. 引用
6. 代码块
7. 表格
8. 链接与图片
9. 分隔线与长文档滚动

## 1. 标题层级

### 三级标题 Heading 3

#### 四级标题 Heading 4

##### 五级标题 Heading 5

###### 六级标题 Heading 6

## 2. 段落与换行

普通段落由连续文本组成，宽度不足时自动换行。Peekpad 的 Markdown 视图按照窗口宽度重排文本，因此拖动窗口边缘、打开或关闭侧栏，以及在设置里切换正文宽度后，每一行折行的位置都会随之变化。

This paragraph mixes English words with 中文和日本語の文章 to check glyph fallback, spacing between scripts and line-breaking behaviour across CJK and Latin text. Inline code such as `view::markdown::render` should use the monospace font without disturbing the baseline rhythm of the surrounding paragraph.

这一行末尾有两个空格，用来测试硬换行。  
这是硬换行之后的第二行，应该紧贴在上一行下面开始新的行，而不是被合并进同一个自然段落。

这是软换行的第一行
这是软换行的第二行，解析为软换行后通常与上一行连成一个段落流。

短段落。

A single-line English paragraph with a deliberately long sentence that keeps going so the renderer has to decide where to break words and how to align the trailing line.

## 3. 强调与行内样式

- 粗体：**strong text**
- 斜体：*emphasis text*
- 粗斜体：***strong and emphasis***
- 删除线：~~struck through~~
- 行内代码：`let value: usize = 42;`
- 组合：**粗体里的 `inline code`**、*斜体里的 [链接](https://example.com)*、~~删除线里的 **粗体**~~

## 4. 列表

### 无序列表

- 第一项：简短条目
- 第二项：稍长一点的条目，用来观察文字在列表项内部的折行与左侧缩进是否整齐
  - 嵌套条目 A
  - 嵌套条目 B，同样包含一段更长的说明文字，看看深层缩进后的可用宽度
    - 第三层条目
- 第三项：包含行内代码 `std::fs::read_dir`
- 第四项：包含 **强调** 与 *斜体*

### 有序列表

1. 打开一个工作簿或 Markdown 文件
2. 使用鼠标滚轮、键盘方向键或滚动条浏览内容
3. 在侧栏切换最近文件与收藏文件
4. 使用搜索框过滤文件名
5. 关闭标签页并回到首页

### 任务列表

- [x] 标题与段落
- [x] 列表与引用
- [x] 代码块与表格
- [ ] 待办事项一
- [ ] 待办事项二

## 5. 引用

> 一级引用：引用块通常使用左侧竖线和略淡的文字颜色。
>
> 第二段引用内容，长度稍长一些，观察引用块内多段文字之间的间距。

> 外层引用
>
> > 嵌套引用：内层引用应该在缩进或竖线层级上与外层区分开。
> >
> > - 引用里的列表项一
> > - 引用里的列表项二

> 引用中的代码：`cargo test --workspace`
>
> ```text
> quoted fenced code block
> line two
> ```

## 6. 代码块

```rust
use std::path::Path;

pub fn extension(path: &Path) -> String {
    path.extension()
        .map(|ext| ext.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

fn main() {
    println!("extension = {}", extension(Path::new("notes.md")));
}
```

```json
{
  "name": "sample",
  "formats": ["xlsx", "md", "txt", "pdf", "png"],
  "readOnly": true,
  "options": {
    "wrap": true,
    "zoom": 1.0
  }
}
```

```bash
cargo test --workspace
cargo build -p peekpad --release
```

```text
没有语言标记的代码块
第二行
第三行
```

缩进式代码块：

    indented code block line one
    indented code block line two

## 7. 表格

| 左对齐 | 居中 | 右对齐 |
| :--- | :---: | ---: |
| alpha | 居中文本 | 1 |
| beta | 较长的一段单元格内容，用来观察表格列宽与换行 | 22 |
| gamma | English cell text | 333 |
| 中文 | 日本語のセル | 4,444 |

| 格式 | 扩展名 | 只读 |
| --- | --- | --- |
| 工作簿 | `.xlsx` `.xlsm` `.xlsb` `.xls` `.ods` | 是 |
| Markdown | `.md` `.markdown` | 是 |
| 纯文本 | `.txt` `.log` `.csv` | 是 |
| PDF | `.pdf` | 是 |
| 图片 | `.png` `.jpg` `.gif` `.webp` `.bmp` | 是 |

## 8. 链接与图片

- 外部链接：[Example Domain](https://example.com)
- 带标题的链接：[示例链接](https://example.com "示例标题")
- 只显示地址的链接：<https://example.com>
- 图片（以替代文字显示）：![示例图片](linked-pic.png)
- 行内图片与文字混排：前缀 ![小图](linked-pic.png) 后缀

## 9. 分隔线与长文档滚动

---

### 9.1 滚动段落一

这是一段用于撑开文档高度的填充文本。它不包含真实信息，只用来让内容超过一屏，从而可以测试滚轮、键盘翻页、Home/End、PageUp/PageDown 以及滚动条拖动的行为。

Lorem ipsum dolor sit amet, consectetur adipiscing elit. Integer posuere erat a ante venenatis dapibus posuere velit aliquet. Cras mattis consectetur purus sit amet fermentum. Donec ullamcorper nulla non metus auctor fringilla.

### 9.2 滚动段落二

第二段填充文本。连续的长段落应当保持良好的行距，并且在窄窗口下自然折行，不会出现文字溢出或与下一段重叠。

Nullam quis risus eget urna mollis ornare vel eu leo. Maecenas faucibus mollis interdum. Aenean lacinia bibendum nulla sed consectetur. Vivamus sagittis lacus vel augue laoreet rutrum faucibus dolor auctor.

### 9.3 滚动段落三

第三段填充文本，包含一个列表，用来确认长文档中混排列表、引用和代码块时的纵向节奏是否一致。

- 条目一
- 条目二
- 条目三

```text
scroll check 01
scroll check 02
scroll check 03
scroll check 04
scroll check 05
scroll check 06
scroll check 07
scroll check 08
scroll check 09
scroll check 10
```

### 9.4 滚动段落四

第四段填充文本。到了这里文档应该已经超过一屏；继续向下滚动可以看到最后的结束语。

> 提示：所有内容都是合成示例。

### 9.5 结束语

文档到此结束。若需要测试其他格式，可以同时打开 `sample-design.xlsx`、`shapes-and-text.xlsx` 或 `linked-pic.png` 进行对照。
