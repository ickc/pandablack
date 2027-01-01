//! `format`: the guard's three outcomes, the normalizations, raw content,
//! how the input is read and the line endings written, and the edits.

use pandablack::{Check, Config, Outcome, Profile};

fn profile(yaml_profile: &str) -> Profile {
    let mut c = Config::parse(yaml_profile, ".panblack.yaml", &mut |_| Err(String::new()))
        .unwrap_or_else(|e| panic!("{e}"));
    c.profiles.remove(0)
}

/// The formatted text, checking its edits and that it is a fixed point.
fn formatted(text: &str, p: &Profile) -> (String, bool) {
    match pandablack::format(text, p) {
        Outcome::Formatted {
            text: out,
            edits,
            by_checks,
            ..
        } => {
            assert_eq!(
                pandablack::apply(text, &edits),
                out,
                "the edits give the text"
            );
            assert_eq!(pandablack::format(&out, p), Outcome::Unchanged, "{out:?}");
            (out, by_checks)
        }
        other => panic!("{text:?}: {other:?}"),
    }
}

#[test]
fn unchanged() {
    let p = Profile::recommended("gfm").unwrap();
    assert_eq!(
        pandablack::format("# Title\n\nText.\n", &p),
        Outcome::Unchanged
    );
    assert_eq!(pandablack::format("", &p), Outcome::Unchanged);
}

#[test]
fn formatted_with_the_same_ast() {
    let p = Profile::recommended("gfm").unwrap();
    let (out, by_checks) = formatted("Title\n=====\n\n* a\n* b\n", &p);
    assert_eq!(out, "# Title\n\n- a\n- b\n");
    assert!(!by_checks);
}

#[test]
fn formatted_by_the_checks() {
    // reflowing trades soft breaks and spaces: the AST changes, the HTML
    // does not
    let p = profile("- check: [source, html]\n  pandoc: {from: gfm, wrap: auto, columns: 20}\n");
    let (out, by_checks) = formatted("one two three four five six seven\n", &p);
    assert_eq!(out, "one two three four\nfive six seven\n");
    assert!(by_checks);
    // (a reference link within a filled line was once a panic of pandadown)
    let p = profile("- check: [source, html]\n  pandoc: {from: pfm, wrap: auto, columns: 20}\n");
    let (out, _) = formatted("one two [x] three four five\n\n[x]: /u\n", &p);
    assert_eq!(out, "one two [x][] three\nfour five\n\n[x]: /u\n");
    let p = profile("- check: [source, html]\n  pandoc: {from: gfm, wrap: none}\n");
    let (out, by_checks) = formatted("one\ntwo\n", &p);
    assert_eq!(out, "one two\n");
    assert!(by_checks);
}

/// An example list in a footnote's definition, inside another list: one of
/// what pandadown's pfm writer cannot write (its DESIGN's closed list, entry 25). Writing
/// it again gives the same text, so the source check passes; the HTML
/// check sees the second list numbered otherwise.
const NUMBERED_NOTE: &str = "x\n\n- (@) a\n\n  [^1]: (@) n\n\n- (@) b\n\nT[^1].\n";

#[test]
fn rejected() {
    let p = profile("- check: [source, html]\n  pandoc: {from: pfm-smart}\n");
    let Outcome::Rejected(r) = pandablack::format(NUMBERED_NOTE, &p) else {
        panic!()
    };
    let failed: Vec<Check> = r.failed.iter().map(|f| f.check).collect();
    assert_eq!(failed, [Check::Html]);
    assert_eq!(r.line, 3, "the paragraph's line");
    assert!(r.failed[0].before != r.failed[0].after, "{:?}", r.failed[0]);
    // the source check alone accepts it
    let p = profile("- check: [source]\n  pandoc: {from: pfm-smart}\n");
    assert!(matches!(
        pandablack::format(NUMBERED_NOTE, &p),
        Outcome::Formatted { .. }
    ));
    // one check alone fails alone
    let p = profile("- check: [html]\n  pandoc: {from: pfm-smart}\n");
    let Outcome::Rejected(r) = pandablack::format(NUMBERED_NOTE, &p) else {
        panic!()
    };
    assert_eq!(r.failed.len(), 1);
    // no checks: anything is accepted
    let p = profile("- check: []\n  pandoc: {from: pfm-smart}\n");
    assert!(matches!(
        pandablack::format(NUMBERED_NOTE, &p),
        Outcome::Formatted {
            by_checks: true,
            ..
        }
    ));
}

#[test]
fn normalizations_apply() {
    // code-block-blank-lines
    let all = profile("- pandoc: {from: commonmark, wrap: preserve}\n");
    let none = profile("- normalize: []\n  pandoc: {from: commonmark, wrap: preserve}\n");
    let text = "```\n\ncode\n\n```\n";
    assert_eq!(formatted(text, &all).0, "```\ncode\n```\n");
    assert_eq!(pandablack::format(text, &none), Outcome::Unchanged);
    // empty-comments: the comment the person wrote to part two lists goes;
    // the writer parts them its own way
    let text = "- a\n\n<!-- -->\n\n- b\n";
    let out = formatted(text, &all).0;
    assert!(!out.contains("<!-- -->"), "{out}");
    let html = |t: &str| pandablack::pandadown::markdown_to_html(t, &all.read_options());
    assert_eq!(html(&out).matches("<ul>").count(), 2, "still two lists");
    assert_eq!(pandablack::format(text, &none), Outcome::Unchanged);
    // table-widths: a grid table's widths, from its dashes
    let grid = "+---+------------------------------------------------------------------------+\n| a | b                                                                      |\n+===+========================================================================+\n| x | y                                                                      |\n+---+------------------------------------------------------------------------+\n";
    let w = profile(
        "- normalize: [table-widths]\n  pandoc: {from: pfm-table_width_attributes, wrap: preserve}\n",
    );
    let out = formatted(grid, &w).0;
    let html = pandablack::pandadown::markdown_to_html(&out, &w.read_options());
    let mut doc = pandablack::pandadown::parse_with(&out, &w.read_options());
    pandablack::normalize(&mut doc, &w.normalize);
    assert!(!pandablack::pandadown::to_html(&doc).contains("<col"));
    assert!(html.contains("<table"), "{html}");
}

#[test]
fn input_as_pandoc_reads_it() {
    let p = profile("- pandoc: {from: gfm, wrap: preserve, eol: lf}\n");
    // a byte order mark and carriage returns go
    let (out, _) = formatted("\u{feff}# A\r\n\r\ntext\r\n", &p);
    assert_eq!(out, "# A\n\ntext\n");
    // tabs are expanded to the tab stop
    let (out, _) = formatted("-\ta\n\n\tcode\n", &p);
    assert!(!out.contains('\t'), "{out:?}");
    let p2 = profile("- pandoc: {from: gfm, wrap: preserve, tab-stop: 2}\n");
    let html = |p: &Profile, t: &str| pandablack::pandadown::markdown_to_html(t, &p.read_options());
    assert_ne!(html(&p, "a\n\n\t  b\n"), html(&p2, "a\n\n\t  b\n"));
}

#[test]
fn line_endings() {
    let crlf = profile("- pandoc: {from: gfm, wrap: preserve, eol: crlf}\n");
    let (out, _) = formatted("* a\n* b\n", &crlf);
    assert_eq!(out, "- a\r\n- b\r\n");
    assert_eq!(
        pandablack::format("- a\r\n- b\r\n", &crlf),
        Outcome::Unchanged
    );
    // without `eol`, LF on every platform
    let unset = profile("- pandoc: {from: gfm, wrap: preserve}\n");
    assert_eq!(formatted("* a\n", &unset).0, "- a\n");
    assert_eq!(formatted("- a\r\n- b\r\n", &unset).0, "- a\n- b\n");
    // `native` is the platform's
    let native = profile("- pandoc: {from: gfm, wrap: preserve, eol: native}\n");
    let expected = if cfg!(windows) { "- a\r\n" } else { "- a\n" };
    assert_eq!(formatted("* a\n", &native).0, expected);
}

#[test]
fn raw_content() {
    let text = "Press <kbd>Ctrl</kbd>.\n\n```{=html}\n<div class=\"note\">\n```\n\n`\\foo`{=latex} and `y`{=typst}\n";
    let p = |raw: &str| {
        profile(&format!(
            "- raw: {raw}\n  pandoc: {{from: commonmark_x-smart, wrap: preserve}}\n"
        ))
    };
    // native: typed HTML as typed; a raw HTML block that reads back alone,
    // natively; what has no native syntax (latex, typst), as attributes
    let native = formatted(text, &p("native")).0;
    assert_eq!(
        native,
        "Press <kbd>Ctrl</kbd>.\n\n<div class=\"note\">\n\n`\\foo`{=latex} and `y`{=typst}\n"
    );
    // attribute: every raw element in the attribute form
    let attribute = formatted(text, &p("attribute")).0;
    assert_eq!(
        attribute,
        "Press `<kbd>`{=html}Ctrl`</kbd>`{=html}.\n\n```{=html}\n<div class=\"note\">\n```\n\n`\\foo`{=latex} and `y`{=typst}\n"
    );
    // auto: native, where everything comes back
    assert_eq!(formatted(text, &p("auto")).0, native);
    // gfm reads no raw attributes: raw makes no difference
    let gfm = |raw: &str| profile(&format!("- raw: {raw}\n  pandoc: {{from: gfm}}\n"));
    let t = "a <b>c</b>\n";
    assert_eq!(pandablack::format(t, &gfm("attribute")), Outcome::Unchanged);
    assert_eq!(pandablack::format(t, &gfm("native")), Outcome::Unchanged);
}

#[test]
fn edits_are_word_by_word() {
    let p = profile("- check: [source, html]\n  pandoc: {from: gfm, wrap: auto, columns: 20}\n");
    let text = "one two three four five six seven\n";
    let Outcome::Formatted { edits, .. } = pandablack::format(text, &p) else {
        panic!()
    };
    // one space became a line ending: one edit, on it
    assert_eq!(edits.len(), 1, "{edits:?}");
    assert_eq!(&text[edits[0].range.clone()], " ");
    assert_eq!(edits[0].text, "\n");
}

#[test]
fn deterministic() {
    let p = Profile::recommended("commonmark_x-smart").unwrap();
    let text = "Title\n===\n\n* a\n* b\n\n| a | b |\n|-|-|\n| 1 | 2 |\n";
    assert_eq!(pandablack::format(text, &p), pandablack::format(text, &p));
}

/// Notes, reference links and examples keep their labels, and an identifier
/// typed stays (pandadown's source_syntax, on in every pfm profile): the
/// same AST, labels included, so no check is needed; nothing of it is in
/// what is written.
#[test]
fn labels_are_kept() {
    let text = "A[^why], b^[inline] and [the manual][man].\n\n[^why]: The reason.\n\n\
                # Results {#results}\n\n(@good) It works.\n\nAs (@good) shows[^2].\n\n\
                [^2]: At the end.\n\n[man]: https://example.org \"The manual\"\n";
    // (the item is no div with bare text, though its label is a div's)
    for from in ["pfm", "pfm-smart"] {
        let p = Profile::recommended(from).unwrap();
        assert_eq!(pandablack::format(text, &p), Outcome::Unchanged, "{from}");
        let (out, by_checks) = formatted("*  a[^x] [B][]\n\n[^x]:   X\n\n[b]:   /b\n", &p);
        assert_eq!(out, "- a[^x] [B]\n\n[^x]: X\n\n[b]: /b\n", "{from}");
        assert!(!by_checks);
    }
}

/// pfm's tables keep their syntax (pandadown's table_syntax, on in every
/// pfm profile): a grid table that fits a pipe table stays a grid table,
/// a pipe table a pipe table; each is formatted in its own syntax.
#[test]
fn tables_keep_their_syntax() {
    let grid = "+---+---+\n| a | b |\n+===+===+\n| 1 | 2 |\n+---+---+\n";
    let pipe = "| a | b |\n|---|---|\n| 1 | 2 |\n";
    for from in ["pfm", "pfm-smart", "pfm-table_width_attributes"] {
        let p = Profile::recommended(from).unwrap();
        assert_eq!(pandablack::format(grid, &p), Outcome::Unchanged, "{from}");
        assert_eq!(pandablack::format(pipe, &p), Outcome::Unchanged, "{from}");
        // drawn by hand: formatted, in the same syntax, by the same AST
        let (out, by_checks) = formatted(
            "+--+----+\n|a |  b |\n+==+====+\n| 1|2   |\n+--+----+\n",
            &p,
        );
        assert_eq!(out, grid, "{from}");
        assert!(!by_checks);
        let (out, by_checks) = formatted("|a|b|\n|-|-|\n|1|2|\n", &p);
        assert_eq!(out, pipe, "{from}");
        assert!(!by_checks);
        // with a caption: the attribute is never written
        let text = format!("{grid}\n: A table {{#t}}\n");
        assert_eq!(pandablack::format(&text, &p), Outcome::Unchanged, "{from}");
    }
    // a configuration's pfm profile too
    let p = profile("- pandoc: {from: pfm, wrap: auto, columns: 40}\n");
    assert_eq!(pandablack::format(grid, &p), Outcome::Unchanged);
    // the CommonMark readings have no grid tables: a pipe table as before
    let p = Profile::recommended("commonmark_x").unwrap();
    assert_eq!(pandablack::format(pipe, &p), Outcome::Unchanged);
}

/// A pipe table with a row longer than the columns: read without
/// table_width_attributes and without the table-widths normalization, pfm
/// (on commonmark_x's base) gives it no widths, as
/// commonmark_x does, so it stays a pipe table and is not rejected.
#[test]
fn a_pipe_table_with_a_long_row_stays_a_pipe_table() {
    let p = profile(
        "- normalize: []\n  check: [source, html]\n  pandoc: {from: pfm-table_width_attributes, wrap: preserve}\n",
    );
    let long = "x".repeat(90);
    let text = format!("| a | b |\n|---|---|\n| 1 | {long} |\n");
    let out = match pandablack::format(&text, &p) {
        Outcome::Unchanged => text.clone(),
        Outcome::Formatted { text, .. } => text,
        other => panic!("{other:?}"),
    };
    assert!(out.starts_with("| a"), "{out}");
    assert!(!out.contains("+---"), "{out}");
}

/// pfm by default: what the text has stays (blank lines in code, line
/// endings in a grid table's cells, comments).
#[test]
fn pfm_drops_nothing() {
    let p = Profile::recommended("pfm-smart").unwrap();
    for text in [
        "```\n\ncode\n\n```\n",
        "- a\n\n<!-- -->\n\n- b\n",
        "+-----+---+\n| a   | b |\n| two |   |\n+=====+===+\n| 1   | 2 |\n+-----+---+\n",
    ] {
        assert_eq!(pandablack::format(text, &p), Outcome::Unchanged, "{text}");
    }
}

/// The metadata block is written again only where that changes its layout
/// alone: a comment, a number, a quoted date stay with the whole block.
#[test]
fn metadata() {
    let p = Profile::recommended("pfm-smart").unwrap();
    let of = |text: &str| match pandablack::format(text, &p) {
        Outcome::Formatted {
            text: out,
            metadata_kept,
            edits,
            ..
        } => {
            assert_eq!(pandablack::apply(text, &edits), out);
            assert_eq!(pandablack::format(&out, &p), Outcome::Unchanged, "{out}");
            (out, metadata_kept)
        }
        other => panic!("{text:?}: {other:?}"),
    };
    for block in [
        "---\n# mine\ntitle:   'x'   # why\ntags: [a,b]\n---\n",
        "---\ntags: [a,b]\n\ntoc-depth: 5\n...\n",
        "---\ntags: [a,b]\nversion: 2.0\n--- \n",
        "---\ndate:  '2026-12-22'\n---\n",
        "---\nbase: &x [a]\nmore: *x\n---\n",
        "---\n# only a comment\n---\n",
    ] {
        let (out, kept) = of(&format!("{block}Text\n====\n"));
        assert_eq!(out, format!("{block}\n# Text\n"));
        assert!(kept);
        assert_eq!(pandablack::format(block, &p), Outcome::Unchanged, "{block}");
    }
    let (out, kept) = of("---\ntitle:   'a # b'\ntags: [a,b]\ndate: 2026-12-22\n...\n\nx\n");
    assert_eq!(
        out,
        "---\ntitle: \"a # b\"\ntags:\n  - a\n  - b\ndate: 2026-12-22\n---\n\nx\n"
    );
    assert!(!kept);
    // a block that is no metadata is text
    let (out, kept) = of("---\n\n# a\n* b\n");
    assert_eq!((out.as_str(), kept), ("---\n\n# a\n\n- b\n", false));
}
