//! The five normalizations, as passes over the AST applied right after
//! every read: on the original and on the formatted text alike, so the
//! checks compare normalized documents and the text is written from one.
//! Each gives up equality with the original in one stated way (panblack's
//! guide, "Normalizations").

use panir::{
    Block, Cell, ColSpec, ColWidth, Inline, Pandoc, VisitMut, walk_block, walk_blocks, walk_cell,
    walk_inline,
};

/// A normalization, by its name in `normalize:`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum Normalization {
    /// Every table column's width becomes the default.
    TableWidths,
    /// Soft line breaks inside table cells become spaces.
    TableCellBreaks,
    /// A code block's leading and trailing blank lines are dropped.
    CodeBlockBlankLines,
    /// A `Plain` directly inside a `Div` becomes a `Para`.
    DivBareText,
    /// A raw HTML block that is only an empty comment (`<!-- -->`) is
    /// dropped.
    EmptyComments,
}

impl Normalization {
    /// All of them, in panblack's order.
    pub const ALL: [Normalization; 5] = [
        Normalization::TableWidths,
        Normalization::TableCellBreaks,
        Normalization::CodeBlockBlankLines,
        Normalization::DivBareText,
        Normalization::EmptyComments,
    ];

    /// Its name in `normalize:`.
    pub fn name(self) -> &'static str {
        match self {
            Normalization::TableWidths => "table-widths",
            Normalization::TableCellBreaks => "table-cell-breaks",
            Normalization::CodeBlockBlankLines => "code-block-blank-lines",
            Normalization::DivBareText => "div-bare-text",
            Normalization::EmptyComments => "empty-comments",
        }
    }

    /// The normalization of this name.
    pub fn from_name(name: &str) -> Option<Normalization> {
        Normalization::ALL.into_iter().find(|n| n.name() == name)
    }
}

/// Is it no div of the document, but pandadown's source_syntax's
/// (`Profile::reading`), around an example's or a note's blocks?
fn holds_a_label(d: &panir::Div) -> bool {
    d.attr
        .attributes
        .iter()
        .any(|(k, _)| ["example-label", "note-label", "note-syntax"].contains(&k.as_str()))
}

/// Apply the normalizations (independent of each other: their order and
/// repetitions do not matter), in the blocks and the metadata.
pub fn normalize(doc: &mut Pandoc, ns: &[Normalization]) {
    if ns.is_empty() {
        return;
    }
    let mut pass = Pass {
        on: |n| ns.contains(&n),
        in_cell: 0,
    };
    pass.visit_pandoc(doc);
}

struct Pass<F: Fn(Normalization) -> bool> {
    on: F,
    /// how many table cells the walk is in
    in_cell: usize,
}

impl<F: Fn(Normalization) -> bool> VisitMut for Pass<F> {
    fn visit_blocks(&mut self, xs: &mut Vec<Block>) {
        if (self.on)(Normalization::EmptyComments) {
            xs.retain(|b| !is_empty_comment(b));
        }
        walk_blocks(self, xs);
    }

    fn visit_block(&mut self, b: &mut Block) {
        walk_block(self, b);
        match b {
            Block::Table(t) if (self.on)(Normalization::TableWidths) => {
                for c in &mut t.col_specs {
                    *c = ColSpec {
                        alignment: c.alignment,
                        width: ColWidth::ColWidthDefault,
                    };
                }
            }
            Block::CodeBlock(c) if (self.on)(Normalization::CodeBlockBlankLines) => {
                let stripped = strip_blank_lines(&c.text);
                if stripped != c.text.as_str() {
                    c.text = stripped.into();
                }
            }
            Block::Div(d) if (self.on)(Normalization::DivBareText) && !holds_a_label(d) => {
                for x in &mut d.content {
                    if let Block::Plain(xs) = x {
                        *x = Block::Para(std::mem::take(xs));
                    }
                }
            }
            _ => {}
        }
    }

    fn visit_cell(&mut self, c: &mut Cell) {
        // (cells only: a caption is a paragraph, which the writer breaks
        // correctly)
        self.in_cell += 1;
        walk_cell(self, c);
        self.in_cell -= 1;
    }

    fn visit_inline(&mut self, x: &mut Inline) {
        walk_inline(self, x);
        if self.in_cell > 0
            && matches!(x, Inline::SoftBreak)
            && (self.on)(Normalization::TableCellBreaks)
        {
            *x = Inline::Space;
        }
    }
}

/// A raw HTML block holding only an empty comment.
fn is_empty_comment(b: &Block) -> bool {
    let Block::RawBlock(r) = b else {
        return false;
    };
    r.format == "html"
        && r.text
            .trim()
            .strip_prefix("<!--")
            .and_then(|t| t.strip_suffix("-->"))
            .is_some_and(|inner| inner.chars().all(char::is_whitespace))
}

/// The text without its leading and trailing lines that are blank (only
/// white space): its lines, the blank ones at each end dropped, joined.
fn strip_blank_lines(text: &str) -> String {
    let lines: Vec<&str> = text.split('\n').collect();
    let blank = |l: &&str| l.chars().all(char::is_whitespace);
    let start = lines.iter().position(|l| !blank(l));
    let Some(start) = start else {
        return String::new();
    };
    let end = lines.iter().rposition(|l| !blank(l)).unwrap_or(start);
    lines[start..=end].join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use pandadown::Extensions;

    fn norm(text: &str, ext: Extensions, ns: &[Normalization]) -> String {
        let mut doc = pandadown::parse(text, ext);
        normalize(&mut doc, ns);
        pandadown::to_html(&doc)
    }

    #[test]
    fn names() {
        for n in Normalization::ALL {
            assert_eq!(Normalization::from_name(n.name()), Some(n));
        }
        assert_eq!(Normalization::from_name("widths"), None);
    }

    #[test]
    fn table_widths() {
        let pfm = Extensions::from_format("pfm-table_width_attributes").unwrap();
        let text = "+-----+---------------------------------------+\n| a   | b                                     |\n+=====+=======================================+\n| x   | y                                     |\n+-----+---------------------------------------+\n";
        let before = pandadown::to_html(&pandadown::parse(text, pfm));
        assert!(before.contains("<col style"), "{before}");
        let after = norm(text, pfm, &[Normalization::TableWidths]);
        assert!(!after.contains("<col"), "{after}");
    }

    #[test]
    fn table_cell_breaks() {
        let pfm = Extensions::from_format("pfm").unwrap();
        let text = "+---+---------+\n| a | wrapped |\n|   | text    |\n+---+---------+\n\nnot\nin a cell\n";
        let mut doc = pandadown::parse(text, pfm);
        let soft = |d: &Pandoc| panir::to_string(d).matches("SoftBreak").count();
        assert_eq!(soft(&doc), 2);
        normalize(&mut doc, &[Normalization::TableCellBreaks]);
        assert_eq!(soft(&doc), 1, "the paragraph's soft break stays");
    }

    #[test]
    fn code_block_blank_lines() {
        let cm = Extensions::COMMONMARK;
        let text = "```\n\n  \ncode\n\nmore\n\n```\n";
        assert_eq!(
            norm(text, cm, &[Normalization::CodeBlockBlankLines]),
            "<pre><code>code\n\nmore</code></pre>\n"
        );
        assert_eq!(strip_blank_lines("\n \n"), "");
    }

    #[test]
    fn div_bare_text() {
        let pfm = Extensions::from_format("pfm").unwrap();
        let text = "::: note\n- a\n:::\n";
        let mut doc = pandadown::parse(text, pfm);
        let Block::Div(d) = &mut doc.blocks[0] else {
            panic!("{:?}", doc.blocks)
        };
        d.content = vec![Block::Plain(vec![Inline::Str("x".into())])];
        normalize(&mut doc, &[Normalization::DivBareText]);
        assert_eq!(
            pandadown::to_html(&doc),
            "<div class=\"note\">\n<p>x</p>\n</div>\n"
        );
    }

    #[test]
    fn empty_comments() {
        let cm = Extensions::COMMONMARK;
        let text = "- a\n\n<!-- -->\n\n- b\n\n<!-- kept -->\n";
        let html = norm(text, cm, &[Normalization::EmptyComments]);
        assert!(!html.contains("<!-- -->"), "{html}");
        assert!(html.contains("<!-- kept -->"), "{html}");
        // and in a block quote
        let html = norm("> <!--\n> -->\n", cm, &[Normalization::EmptyComments]);
        assert_eq!(html, pandadown::to_html(&pandadown::parse(">\n", cm)));
    }

    #[test]
    fn none_changes_nothing() {
        let cm = Extensions::COMMONMARK;
        let text = "<!-- -->\n\n```\n\ncode\n```\n";
        assert_eq!(
            norm(text, cm, &[]),
            pandadown::to_html(&pandadown::parse(text, cm))
        );
    }
}
