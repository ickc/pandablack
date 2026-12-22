//! Formatting a text with a profile, and the guard that decides whether
//! the result can be trusted (panblack's design notes, "Guard algorithm"):
//!
//! ```text
//! A  = parse(x)            (normalized)
//! x' = write(A)
//! A' = parse(x')           (normalized)
//! A == A'                              -> accept (no check rendered)
//! every check renders A and A' alike   -> accept
//! else                                 -> reject, with the failed checks
//! ```

use pandadown::Extension;
use panir::{
    Block, Inline, MetaValue, Pandoc, Visit, VisitMut, walk_block_ref, walk_inline, walk_inline_ref,
};

use crate::config::{Check, Profile, Raw};
use crate::diff::{self, Edit};
use crate::normalize::normalize;

/// What formatting a text gave.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The text is formatted already.
    Unchanged,
    /// The formatted text, and the edits that make it from the original
    /// (word by word, in order, apart: see [`crate::edits`]).
    Formatted {
        text: String,
        edits: Vec<Edit>,
        /// Accepted by the checks rather than by the same AST (for a
        /// verbose report).
        by_checks: bool,
        /// The YAML metadata block is as it was typed: it holds what
        /// writing it again would lose (a comment, a number's type).
        metadata_kept: bool,
    },
    /// The formatted text would read differently: the original is kept.
    Rejected(Rejection),
}

/// Why a text was not formatted.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Rejection {
    /// The checks that failed, each with what it rendered.
    pub failed: Vec<CheckFailure>,
    /// The first place that differs: a line of the original, from 1.
    pub line: usize,
}

/// A check that rendered the original and the formatted text differently.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct CheckFailure {
    pub check: Check,
    /// The renders, surrounding white space stripped.
    pub before: String,
    pub after: String,
}

/// Format a text with a profile.
///
/// The text is read as the `pandoc` command reads a file (a byte order
/// mark and every carriage return dropped, tabs expanded to the
/// profile's `tab-stop`); the profile's normalizations are applied after
/// every read; the result has the profile's line endings. Deterministic,
/// and linear in the text's length (reading and writing are; the edits
/// are about linear).
pub fn format(text: &str, profile: &Profile) -> Outcome {
    let source = source_text(text);
    let a = read(&source, profile);
    let kept = kept_block(&source, &a, profile);
    let written = write_keeping(&a, kept, profile);
    let out = with_eol(&written, profile);
    if out == text {
        return Outcome::Unchanged;
    }
    let a2 = read(&written, profile);
    let by_checks = a != a2;
    if by_checks {
        let failed = judge(&a, &a2, &written, kept, profile);
        if !failed.is_empty() {
            let line = first_place(text, &written, &out, profile);
            return Outcome::Rejected(Rejection { failed, line });
        }
    }
    let edits = diff::edits(text, &out);
    Outcome::Formatted {
        text: out,
        edits,
        by_checks,
        metadata_kept: kept.is_some(),
    }
}

/// The YAML metadata block, with its delimiters, if it is to be kept as it
/// was typed: where writing it again would lose what a YAML reader sees and
/// the AST does not have, a comment, an anchor, a tag, a value's type
/// (`toc-depth: 5`, a number, is `"5"` in pandoc's metadata).
fn kept_block<'a>(source: &'a str, doc: &Pandoc, profile: &Profile) -> Option<&'a str> {
    let n = pandadown::metadata_block(source, &profile.read_options())?;
    let block = lines_of(source, n);
    let mut meta = Pandoc::new(Vec::new());
    meta.meta = doc.meta.clone();
    let written = write(&meta, profile);
    let same = crate::yaml::same_but_layout(inside(block), inside(&written));
    (!same).then_some(block)
}

/// The first `n` lines, with their line endings.
fn lines_of(text: &str, n: usize) -> &str {
    let end = text.match_indices('\n').nth(n - 1).map(|(i, _)| i + 1);
    &text[..end.unwrap_or(text.len())]
}

/// A metadata block without its first and last lines.
fn inside(block: &str) -> &str {
    let from = block.find('\n').map_or(block.len(), |i| i + 1);
    let rest = &block[from..];
    let to = rest.trim_end_matches('\n').rfind('\n').map_or(0, |i| i + 1);
    &rest[..to]
}

/// Write, with the metadata block as `kept`, if there is one.
fn write_keeping(doc: &Pandoc, kept: Option<&str>, profile: &Profile) -> String {
    let Some(block) = kept else {
        return write(doc, profile);
    };
    let body = write(&Pandoc::new(doc.blocks.clone()), profile);
    let mut out = block.to_owned();
    if !out.ends_with('\n') {
        out.push('\n');
    }
    if !body.is_empty() {
        out.push('\n');
        out.push_str(&body);
    }
    out
}

/// The text as the `pandoc` command reads it: without a byte order mark,
/// and without carriage returns (all of them: a lone one is no line ending
/// to pandoc's command, as it is to CommonMark's reader).
fn source_text(text: &str) -> std::borrow::Cow<'_, str> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    if text.contains('\r') {
        text.replace('\r', "").into()
    } else {
        text.into()
    }
}

/// Read and normalize.
fn read(text: &str, profile: &Profile) -> Pandoc {
    let mut doc = pandadown::parse_with(text, &profile.read_options());
    normalize(&mut doc, &profile.normalize);
    doc
}

/// Write with the profile's raw syntax (line endings `\n`).
fn write(doc: &Pandoc, profile: &Profile) -> String {
    let opts = profile.write_options();
    // the attribute form needs the reader to read it
    let writer = profile.writing();
    let attribute = writer
        .without(Extension::RawHtml)
        .without(Extension::RawTex);
    if !profile.reader.has(Extension::RawAttribute) || !profile.writer.has(Extension::RawAttribute)
    {
        return pandadown::to_markdown_with(doc, writer, &opts);
    }
    match profile.raw {
        Raw::Native => pandadown::to_markdown_with(doc, writer, &opts),
        Raw::Attribute => pandadown::to_markdown_with(doc, attribute, &opts),
        Raw::Auto => {
            let native = pandadown::to_markdown_with(doc, writer, &opts);
            let before = raw_elements(doc);
            if before.is_empty() {
                return native;
            }
            let back = read(&native, profile);
            if raw_elements(&back) == before {
                native
            } else {
                pandadown::to_markdown_with(doc, attribute, &opts)
            }
        }
    }
}

/// The raw elements (blocks and inlines) of a document, in order: each its
/// format and text.
fn raw_elements(doc: &Pandoc) -> Vec<(String, String)> {
    struct Raws(Vec<(String, String)>);
    impl Visit for Raws {
        fn visit_block(&mut self, b: &Block) {
            if let Block::RawBlock(r) = b {
                self.0.push((r.format.to_string(), r.text.to_string()));
            }
            walk_block_ref(self, b);
        }
        fn visit_inline(&mut self, x: &Inline) {
            if let Inline::RawInline(r) = x {
                self.0.push((r.format.to_string(), r.text.to_string()));
            }
            walk_inline_ref(self, x);
        }
    }
    let mut v = Raws(Vec::new());
    v.visit_pandoc(doc);
    v.0
}

fn with_eol(text: &str, profile: &Profile) -> String {
    if profile.eol.crlf() {
        text.replace('\n', "\r\n")
    } else {
        text.to_owned()
    }
}

/// The checks that render the two documents differently (`written` is
/// `write(a)`, which the `source` check compares with `write(a2)`).
fn judge(
    a: &Pandoc,
    a2: &Pandoc,
    written: &str,
    kept: Option<&str>,
    profile: &Profile,
) -> Vec<CheckFailure> {
    let mut failed = Vec::new();
    for &check in &profile.checks {
        let (before, after) = match check {
            Check::Source => (written.to_owned(), write_keeping(a2, kept, profile)),
            Check::Html => (
                render_html(&unrecorded(a, profile)),
                render_html(&unrecorded(a2, profile)),
            ),
        };
        let (before, after) = (before.trim(), after.trim());
        if before != after {
            failed.push(CheckFailure {
                check,
                before: before.to_owned(),
                after: after.to_owned(),
            });
        }
    }
    failed
}

/// The document without what pandablack's own reading records and
/// pandoc's does not: pfm tables' `table-syntax` (pandadown's
/// table_syntax, [`Profile::reading`]). The checks render what pandoc
/// would; the guard's own comparison of the ASTs keeps it.
fn unrecorded<'a>(doc: &'a Pandoc, profile: &Profile) -> std::borrow::Cow<'a, Pandoc> {
    if profile.reading() == profile.reader {
        return std::borrow::Cow::Borrowed(doc);
    }
    struct Unmark;
    impl VisitMut for Unmark {
        fn visit_block(&mut self, b: &mut Block) {
            if let Block::Table(t) = b {
                t.attr.attributes.retain(|(k, _)| k != "table-syntax");
            }
            panir::walk_block(self, b);
        }
    }
    let mut doc = doc.clone();
    Unmark.visit_pandoc(&mut doc);
    std::borrow::Cow::Owned(doc)
}

/// The `html` check's render: every metadata field (its value rendered as
/// HTML, as pandoc's `$meta-json$` renders it), then the body; without
/// wrapping, as panblack's checks render (a soft break is a space: where
/// a target breaks its lines does not change what it means).
pub(crate) fn render_html(doc: &Pandoc) -> String {
    struct Unwrap;
    impl VisitMut for Unwrap {
        fn visit_inline(&mut self, x: &mut Inline) {
            walk_inline(self, x);
            if matches!(x, Inline::SoftBreak) {
                *x = Inline::Space;
            }
        }
    }
    let mut doc = doc.clone();
    Unwrap.visit_pandoc(&mut doc);
    let doc = &doc;
    let mut out = String::new();
    for (k, v) in &doc.meta {
        out.push_str(k.as_str());
        out.push_str(": ");
        meta_html(v, &mut out);
        out.push('\n');
    }
    out.push_str(&pandadown::to_html(&Pandoc::new(doc.blocks.clone())));
    out
}

fn meta_html(v: &MetaValue, out: &mut String) {
    match v {
        MetaValue::MetaMap(m) => {
            out.push('{');
            for (k, v) in m {
                out.push_str(k.as_str());
                out.push_str(": ");
                meta_html(v, out);
                out.push_str(", ");
            }
            out.push('}');
        }
        MetaValue::MetaList(xs) => {
            out.push('[');
            for x in xs {
                meta_html(x, out);
                out.push_str(", ");
            }
            out.push(']');
        }
        MetaValue::MetaBool(b) => out.push_str(if *b { "true" } else { "false" }),
        MetaValue::MetaString(s) => out.push_str(&format!("{:?}", s.as_str())),
        MetaValue::MetaInlines(xs) => {
            let html = pandadown::to_html(&Pandoc::new(vec![Block::Plain(xs.clone())]));
            out.push_str(&format!("{:?}", html.trim()));
        }
        MetaValue::MetaBlocks(bs) => {
            let html = pandadown::to_html(&Pandoc::new(bs.clone()));
            out.push_str(&format!("{:?}", html.trim()));
        }
    }
}

/// The first place where the formatted text reads differently, as a line
/// of the original: the first top-level block whose HTML differs (each
/// side's blocks in order, with the HTML of what a normalization changes
/// left out of the comparison: empty comments, column widths); else (the
/// metadata, or only a second run, differs) the first line the formatting
/// changed.
fn first_place(original: &str, written: &str, out: &str, profile: &Profile) -> usize {
    use crate::normalize::Normalization as N;
    // (as pandoc reads: without what pandablack's own reading records)
    let mut opts = profile.read_options();
    opts.extensions = profile.reader;
    let canon = |html: &str| {
        let mut s = html.trim().to_owned();
        if profile.normalize.contains(&N::TableWidths) {
            while let (Some(i), Some(j)) = (s.find("<colgroup>"), s.find("</colgroup>")) {
                if j < i {
                    break;
                }
                let mut end = j + "</colgroup>".len();
                if s[end..].starts_with('\n') {
                    end += 1;
                }
                s.replace_range(i..end, "");
            }
            // (and a table's own width)
            let mut from = 0;
            while let Some(k) = s[from..].find("<table style=\"width:") {
                let at = from + k + "<table".len();
                let Some(end) = s[at + " style=\"".len()..].find('"') else {
                    break;
                };
                s.replace_range(at..at + " style=\"".len() + end + 1, "");
                from = at;
            }
        }
        s
    };
    let skip = |html: &str| {
        let t = html.trim();
        profile.normalize.contains(&N::EmptyComments)
            && t.strip_prefix("<!--")
                .and_then(|t| t.strip_suffix("-->"))
                .is_some_and(|inner| inner.trim().is_empty())
    };
    let before: Vec<_> = pandadown::markdown_to_html_blocks(&source_text(original), &opts)
        .into_iter()
        .filter(|b| b.lines.is_some() && !skip(&b.html))
        .collect();
    let after: Vec<_> = pandadown::markdown_to_html_blocks(written, &opts)
        .into_iter()
        .filter(|b| b.lines.is_some() && !skip(&b.html))
        .collect();
    for (i, b) in before.iter().enumerate() {
        match after.get(i) {
            Some(x) if canon(&x.html) == canon(&b.html) => {}
            _ => return b.lines.map_or(1, |l| l.0),
        }
    }
    if after.len() > before.len() {
        return before.last().and_then(|b| b.lines).map_or(1, |l| l.1);
    }
    // the first line the formatting changes
    let first = diff::edits(original, out)
        .first()
        .map_or(0, |e| e.range.start);
    1 + original[..first].matches('\n').count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_place_is_the_first_block_that_reads_differently() {
        let p = Profile::recommended("gfm").unwrap();
        // the first change (line 1) renders the same; the third block not
        let original = "Title\n===\n\nsame\n\nold\ntext\n";
        let written = "# Title\n\nsame\n\nnew\ntext\n";
        assert_eq!(first_place(original, written, written, &p), 6);
        // a block missing at the end: its last line
        assert_eq!(first_place("a\n\nb\n", "a\n\nb\n\nc\n", "", &p), 3);
        // the same blocks (the metadata differs): the first changed line
        let original = "---\ntitle: a\n---\n\nx\n";
        let written = "---\ntitle: b\n---\n\nx\n";
        assert_eq!(first_place(original, written, written, &p), 2);
        // what the normalizations change is not a difference
        let p = Profile::recommended("pfm-table_width_attributes").unwrap();
        let wide = "+---+------------------------------------------------------------------------+\n| a | b                                                                      |\n+===+========================================================================+\n| x | y                                                                      |\n+---+------------------------------------------------------------------------+\n";
        let narrow = "| a | b |\n|---|---|\n| x | y |\n";
        let original = format!("{wide}\nsame\n\nold\n");
        let written = format!("{narrow}\nsame\n\nnew\n");
        assert_eq!(first_place(&original, &written, &written, &p), 9);
    }
}
