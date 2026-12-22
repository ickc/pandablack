//! `.panblack.yaml`: every key, every refusal and its message, and which
//! profile covers a path (panblack's configuration guide).

use pandablack::pandadown::{Extension, Extensions, Wrap};
use pandablack::{Check, Config, ConfigError, Eol, ErrorKind, Normalization, Profile, Raw};

fn no_files(path: &str) -> Result<String, String> {
    Err(format!("no file {path}"))
}

fn parse(yaml: &str) -> Result<Config, ConfigError> {
    Config::parse(yaml, ".panblack.yaml", &mut no_files)
}

fn one(yaml: &str) -> Profile {
    let mut c = parse(yaml).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(c.profiles.len(), 1);
    c.profiles.remove(0)
}

fn err(yaml: &str) -> ConfigError {
    parse(yaml).expect_err("an error")
}

/// A profile with a reading pandablack has, and more.
fn with(more: &str) -> String {
    format!("- paths: [docs]\n  pandoc:\n    from: gfm\n{more}")
}

#[test]
fn defaults() {
    let p = one("- pandoc: {from: commonmark}\n");
    assert_eq!(p.number, 1);
    assert!(p.paths.is_empty());
    assert_eq!(p.exts, ["md", "markdown"]);
    let ex: Vec<&str> = p.excludes.iter().map(|e| e.pattern.as_str()).collect();
    assert_eq!(ex, [".git/", ".pytest_cache/"]);
    assert_eq!(p.checks, [Check::Source]);
    assert_eq!(p.normalize, Normalization::ALL);
    assert_eq!(p.raw, Raw::Native);
    assert!(p.hooks.is_empty());
    assert_eq!(
        (p.from.as_str(), p.to.as_str()),
        ("commonmark", "commonmark")
    );
    assert_eq!(p.reader, Extensions::COMMONMARK);
    assert_eq!(p.writer, Extensions::COMMONMARK);
    assert_eq!(p.wrap, Wrap::Auto);
    assert_eq!((p.columns, p.tab_stop), (72, 4));
    assert_eq!(p.eol, Eol::Native);
}

#[test]
fn every_key() {
    let p = one("- paths: [pages, README.md]
  exts: [md, txt]
  excludes: ['drafts/', '*.tmp.md']
  check: [source, html]
  normalize: [table-cell-breaks, empty-comments]
  raw: auto
  hooks:
    - [prettier, --check, '{path}']
  pandoc:
    from: commonmark_x-smart
    to: commonmark_x-smart-raw_attribute
    wrap: preserve
    columns: 100
    tab-stop: 2
    eol: crlf
    markdown-headings: atx
    reference-links: false
    reference-location: document
    ascii: false
    indented-code-classes: []
");
    assert_eq!(p.paths, ["pages", "README.md"]);
    assert_eq!(p.exts, ["md", "txt"]);
    assert_eq!(p.excludes.len(), 2);
    assert_eq!(p.checks, [Check::Source, Check::Html]);
    assert_eq!(
        p.normalize,
        [Normalization::TableCellBreaks, Normalization::EmptyComments]
    );
    assert_eq!(p.raw, Raw::Auto);
    assert_eq!(p.hooks, [vec!["prettier", "--check", "{path}"]]);
    let x = Extensions::COMMONMARK_X.without(Extension::Smart);
    assert_eq!(p.reader, x);
    assert_eq!(p.writer, x.without(Extension::RawAttribute));
    assert_eq!(p.wrap, Wrap::Preserve);
    assert_eq!((p.columns, p.tab_stop), (100, 2));
    assert_eq!(p.eol, Eol::Crlf);
    for (v, w) in [("auto", Wrap::Auto), ("none", Wrap::None)] {
        assert_eq!(one(&with(&format!("    wrap: {v}\n"))).wrap, w);
    }
    for (v, e) in [("lf", Eol::Lf), ("native", Eol::Native)] {
        assert_eq!(one(&with(&format!("    eol: {v}\n"))).eol, e);
    }
    for (v, r) in [("native", Raw::Native), ("attribute", Raw::Attribute)] {
        let p = one(&format!("- raw: {v}\n  pandoc: {{from: commonmark_x}}\n"));
        assert_eq!(p.raw, r);
    }
    assert!(
        one("- normalize: []\n  pandoc: {from: gfm}\n")
            .normalize
            .is_empty()
    );
    assert!(
        one("- check: []\n  pandoc: {from: gfm}\n")
            .checks
            .is_empty()
    );
    // pandoc's other names for from and to
    let p = one("- pandoc: {reader: gfm-smart, writer: gfm}\n");
    assert_eq!(p.reader, Extensions::GFM.without(Extension::Smart));
    assert_eq!(p.writer, Extensions::GFM);
    // html5 is pandoc's html
    assert_eq!(
        one("- check: [html5]\n  pandoc: {from: gfm}\n").checks,
        [Check::Html]
    );
}

#[test]
fn pfm() {
    let p = one("- pandoc: {from: pfm-smart}\n");
    assert!(p.reader.is_pfm());
    // by default nothing the text has is dropped; widths go only where
    // table_width_attributes (pfm's default) does not state them
    assert_eq!(p.normalize, [Normalization::DivBareText]);
    let p = one("- pandoc: {from: pfm-table_width_attributes}\n");
    assert_eq!(
        p.normalize,
        [Normalization::TableWidths, Normalization::DivBareText]
    );
    let x = one("- pandoc: {from: commonmark_x}\n");
    assert_eq!(x.normalize, Normalization::ALL);
    // source_syntax and table_syntax: on in every pfm profile, reading and
    // writing; not names a configuration gives; the CommonMark readings without it; the
    // profile's extensions as written
    assert!(p.reading().has(Extension::TableSyntax) && p.writing().has(Extension::TableSyntax));
    assert!(!p.reader.has(Extension::TableSyntax) && !p.writer.has(Extension::TableSyntax));
    assert!(p.reading().has(Extension::SourceSyntax) && p.writing().has(Extension::SourceSyntax));
    assert_eq!(
        p.reading(),
        p.reader
            .with(Extension::SourceSyntax)
            .with(Extension::TableSyntax)
    );
    let p = one("- pandoc: {from: pfm, to: pfm-smart}\n");
    assert!(p.reading().has(Extension::TableSyntax) && p.writing().has(Extension::TableSyntax));
    assert!(!p.writing().has(Extension::Smart));
    for spec in [
        "from: pfm+table_syntax",
        "from: pfm-table_syntax",
        "from: pfm, to: pfm-table_syntax",
        "from: pfm+source_syntax",
        "from: pfm, to: pfm-source_syntax",
    ] {
        let e = err(&format!("- paths: [notes]\n  pandoc: {{{spec}}}\n"));
        assert_eq!(e.kind, ErrorKind::Invalid, "{spec}");
        assert!(e.to_string().contains("_syntax is pandablack's own"), "{e}");
    }
    let p = one("- pandoc: {from: commonmark_x}\n");
    assert_eq!((p.reading(), p.writing()), (p.reader, p.writer));
    let e = err("- paths: [notes]\n  normalize: [table-widths]\n  pandoc: {from: pfm}\n");
    assert_eq!(e.kind, ErrorKind::Refused);
    assert_eq!(
        e.to_string(),
        ".panblack.yaml, profile 1 (paths: [notes]): normalize: table-widths would delete the widths that pfm's table_width_attributes states in tables' captions; leave it out, or read with pfm-table_width_attributes.\n  pandablack formats commonmark, commonmark_x, gfm and pfm."
    );
}

#[test]
fn defaults_file() {
    let mut read = |path: &str| match path {
        "fmt.yaml" => Ok("from: gfm\nwrap: none\ncolumns: 60\n".to_owned()),
        "bad.yaml" => Ok("filters: [x]\n".to_owned()),
        "nested.yaml" => Ok("defaults: other.yaml\n".to_owned()),
        p => Err(format!("{p}: no such file")),
    };
    let c = Config::parse(
        "- defaults: fmt.yaml\n  pandoc:\n    columns: 80\n",
        ".panblack.yaml",
        &mut read,
    )
    .unwrap();
    let p = &c.profiles[0];
    assert_eq!(p.reader, Extensions::GFM);
    assert_eq!(p.wrap, Wrap::None);
    assert_eq!(p.columns, 80, "the inline keys win");
    let e = Config::parse("- defaults: bad.yaml\n", ".panblack.yaml", &mut read).unwrap_err();
    assert_eq!(
        e.to_string(),
        ".panblack.yaml: profile 1: defaults: bad.yaml: unsupported key(s) filters; expected one of from, reader, columns, tab-stop, indented-code-classes, abbreviations, to, writer, wrap, markdown-headings, reference-links, reference-location, ascii, eol"
    );
    let e = Config::parse("- defaults: nested.yaml\n", ".panblack.yaml", &mut read).unwrap_err();
    assert!(e.to_string().contains("unsupported key(s) defaults"), "{e}");
    let e = Config::parse("- defaults: gone.yaml\n", ".panblack.yaml", &mut read).unwrap_err();
    assert_eq!(
        e.to_string(),
        ".panblack.yaml: profile 1: defaults: gone.yaml: gone.yaml: no such file"
    );
    // the defaults file's from is refused as an inline one is
    let mut md = |_: &str| Ok("from: markdown\n".to_owned());
    let e = Config::parse("- defaults: d.yaml\n", ".panblack.yaml", &mut md).unwrap_err();
    assert_eq!(e.kind, ErrorKind::Refused);
}

#[test]
fn invalid() {
    let cases = [
        (
            "- path: [x]\n",
            ".panblack.yaml: profile 1: unsupported key(s) path; expected one of paths, exts, excludes, check, normalize, raw, defaults, pandoc, ipynb, hooks",
        ),
        (
            "- pandoc: {from: gfm, output-file: x}\n",
            ".panblack.yaml: profile 1: pandoc: unsupported key(s) output-file; expected one of from, reader, columns, tab-stop, indented-code-classes, abbreviations, to, writer, wrap, markdown-headings, reference-links, reference-location, ascii, eol",
        ),
        (
            "paths: [x]\n",
            ".panblack.yaml: expected a list of profiles, not a mapping",
        ),
        (
            "- paths: x\n",
            ".panblack.yaml: profile 1: paths: expected a list of strings, not a string (line 1)",
        ),
        (
            "- normalize: [widths]\n  pandoc: {from: gfm}\n",
            ".panblack.yaml: profile 1: unknown normalization \"widths\"; expected one of table-widths, table-cell-breaks, code-block-blank-lines, div-bare-text, empty-comments",
        ),
        (
            "- raw: typed\n  pandoc: {from: gfm}\n",
            ".panblack.yaml: profile 1: raw: unknown syntax \"typed\"; expected one of native, attribute, auto, pandoc",
        ),
        (
            "- hooks: [[]]\n  pandoc: {from: gfm}\n",
            ".panblack.yaml: profile 1: hooks: a command can't be empty",
        ),
        (
            "- pandoc: {from: gfm, to: commonmark}\n",
            ".panblack.yaml: profile 1: pandoc: to: commonmark must be from's format (gfm), with other extensions if any",
        ),
        (
            "- pandoc: {from: gfm, wrap: always}\n",
            ".panblack.yaml: profile 1: pandoc: wrap: \"always\"; expected one of auto, none, preserve",
        ),
        (
            "- pandoc: {from: gfm, eol: cr}\n",
            ".panblack.yaml: profile 1: pandoc: eol: \"cr\"; expected one of lf, crlf, native",
        ),
        (
            "- pandoc: {from: gfm, columns: 0}\n",
            ".panblack.yaml: profile 1: pandoc: columns: expected an integer of at least 1 (line 1)",
        ),
        (
            "- pandoc: {from: gfm, reader: gfm}\n",
            ".panblack.yaml: profile 1: pandoc: from is given twice (as from and reader, or to and writer)",
        ),
        (
            "- excludes: ['[x']\n  pandoc: {from: gfm}\n",
            ".panblack.yaml: profile 1: bad exclude \"[x\": an unclosed `[`",
        ),
        (
            "- a: [1\n",
            ".panblack.yaml: line 2, column 1: while parsing a flow sequence, expected ',' or ']'",
        ),
    ];
    for (yaml, message) in cases {
        let e = err(yaml);
        assert_eq!(e.kind, ErrorKind::Invalid, "{yaml}");
        assert_eq!(e.to_string(), message, "{yaml}");
    }
    // an empty configuration has no profiles
    assert!(parse("").unwrap().profiles.is_empty());
}

/// Each refusal, and its message: the profile, its paths, the key and
/// why, then panblack, then what pandablack formats.
#[test]
fn refusals() {
    let tail = "\n  Format these files with panblack (https://github.com/ickc/panblack), which runs pandoc.\n  pandablack formats commonmark, commonmark_x, gfm and pfm.";
    let cases = [
        (
            "- paths: [posts]\n  pandoc:\n    from: markdown-smart\n",
            "from: markdown is pandoc's markdown, which only pandoc reads.",
        ),
        (
            "- paths: [posts]\n",
            "from is not set, so it is pandoc's default, markdown, which only pandoc reads.",
        ),
        (
            "- paths: [posts]\n  pandoc: {from: markdown_strict}\n",
            "from: markdown_strict is pandoc's markdown, which only pandoc reads.",
        ),
        (
            "- paths: [posts]\n  pandoc: {from: rst}\n",
            "from: rst is not a format pandablack reads.",
        ),
        (
            "- paths: [posts]\n  pandoc: {from: gfm+east_asian_line_breaks+citations}\n",
            "from: gfm+east_asian_line_breaks+citations: pandadown does not know the extension citations.",
        ),
        (
            "- paths: [posts]\n  pandoc: {from: gfm+sourcepos}\n",
            "from: gfm+sourcepos: pandadown does not read with sourcepos.",
        ),
        (
            "- paths: [posts]\n  pandoc: {from: gfm, to: gfm+citations}\n",
            "to: gfm+citations: pandadown does not know the extension citations.",
        ),
        (
            "- paths: [posts]\n  check: [source, latex]\n  pandoc: {from: gfm}\n",
            "check: latex renders with pandoc's latex writer, which pandablack does not have (its checks: source, html).",
        ),
        (
            "- paths: [posts]\n  check: [html-smart]\n  pandoc: {from: gfm}\n",
            "check: html-smart renders with pandoc's html writer, which pandablack does not have (its checks: source, html).",
        ),
        (
            "- paths: [posts]\n  raw: pandoc\n  pandoc: {from: commonmark_x}\n",
            "raw: pandoc leaves raw content to pandoc's markdown writer, which pandablack does not have.",
        ),
        (
            "- paths: [posts]\n  ipynb: {cell-format: gfm}\n  pandoc: {from: gfm}\n",
            "ipynb: is for notebooks, which pandablack does not format.",
        ),
        (
            "- paths: [posts]\n  exts: [ipynb]\n  pandoc: {from: gfm}\n",
            "it takes notebooks (.ipynb), which pandablack does not format.",
        ),
        (
            "- paths: [posts]\n  pandoc: {from: gfm, markdown-headings: setext}\n",
            "pandoc: markdown-headings: pandadown's writer has no such option; it writes ATX headings (`#`).",
        ),
        (
            "- paths: [posts]\n  pandoc: {from: gfm, reference-links: true}\n",
            "pandoc: reference-links: pandadown's writer has no such option; it writes inline links.",
        ),
        (
            "- paths: [posts]\n  pandoc: {from: gfm, reference-location: block}\n",
            "pandoc: reference-location: pandadown's writer has no such option; it writes notes at the end of the document.",
        ),
        (
            "- paths: [posts]\n  pandoc: {from: gfm, ascii: true}\n",
            "pandoc: ascii: pandadown's writer has no such option; it writes characters as they are.",
        ),
        (
            "- paths: [posts]\n  pandoc: {from: gfm, indented-code-classes: [haskell]}\n",
            "pandoc: indented-code-classes: pandadown's reader has no such option.",
        ),
        (
            "- paths: [posts]\n  pandoc: {from: commonmark_x, abbreviations: abbrevs.txt}\n",
            "pandoc: abbreviations: pandadown's reader takes smart's abbreviations from its own list, not from a file.",
        ),
    ];
    for (yaml, why) in cases {
        let e = err(yaml);
        assert_eq!(e.kind, ErrorKind::Refused, "{yaml}");
        assert_eq!(e.profile, Some(1));
        assert_eq!(
            e.to_string(),
            format!(".panblack.yaml, profile 1 (paths: [posts]): {why}{tail}"),
            "{yaml}"
        );
    }
    // the proposal's example: the second profile, refused before any file
    // is touched, though the first is fine
    let e = err(
        "- paths: [notes]\n  pandoc: {from: gfm}\n- paths: [posts]\n  pandoc:\n    from: markdown\n",
    );
    assert_eq!(
        e.to_string(),
        format!(
            ".panblack.yaml, profile 2 (paths: [posts]): from: markdown is pandoc's markdown, which only pandoc reads.{tail}"
        )
    );
    // pfm's refusals do not send the person to panblack, which reads no pfm
    let e = err("- paths: [notes]\n  check: [latex]\n  pandoc: {from: pfm}\n");
    assert_eq!(
        e.to_string(),
        ".panblack.yaml, profile 1 (paths: [notes]): check: latex renders with pandoc's latex writer, which pandablack does not have (its checks: source, html).\n  pandablack formats commonmark, commonmark_x, gfm and pfm."
    );
}

#[test]
fn profile_for() {
    let c = parse(
        "- paths: [docs, README.md, notes/one.markdown]
  excludes: [.git/, drafts/, '*.tmp.md', /docs/old]
  pandoc: {from: commonmark}
- paths: [blog]
  exts: [md, txt]
  pandoc: {from: gfm}
- paths: [.]
  exts: [mdx]
  pandoc: {from: gfm}
",
    )
    .unwrap();
    let n = |path: &str| c.profile_for(path).unwrap().map(|p| p.number);
    // a folder's files with one of the extensions, at any depth
    assert_eq!(n("docs/a.md"), Some(1));
    assert_eq!(n("./docs/sub/b.markdown"), Some(1));
    assert_eq!(n("docs/a.txt"), None);
    // a listed file, whatever its extension
    assert_eq!(n("README.md"), Some(1));
    assert_eq!(n("notes/one.markdown"), Some(1));
    assert_eq!(n("notes/two.markdown"), None);
    // excludes: folders only, names at any depth, anchored
    assert_eq!(n("docs/drafts/a.md"), None);
    assert_eq!(n("docs/x/drafts/a.md"), None);
    assert_eq!(n("docs/a.tmp.md"), None);
    assert_eq!(n("docs/old/a.md"), None);
    assert_eq!(n("docs/new/old/a.md"), Some(1));
    // the default excludes are replaced by a profile's own
    assert_eq!(n("docs/.pytest_cache/a.md"), Some(1));
    assert_eq!(n("blog/.pytest_cache/a.md"), None);
    assert_eq!(n("blog/x.txt"), Some(2));
    assert_eq!(n("x.mdx"), Some(3));
    assert_eq!(n("blog/a.mdx"), Some(3));
    // outside, or going up
    assert_eq!(n("other/a.md"), None);
    assert_eq!(n("../docs/a.md"), None);
    assert_eq!(n("/docs/a.md"), None);
    // a file two profiles cover is an error
    let c = parse(
        "- paths: [docs]\n  pandoc: {from: gfm}\n- paths: [docs/a.md]\n  pandoc: {from: gfm}\n",
    )
    .unwrap();
    let e = c.profile_for("docs/a.md").unwrap_err();
    assert_eq!(e.profiles, [1, 2]);
    assert_eq!(
        e.to_string(),
        "docs/a.md: matched by profiles 1 and 2; a file must be matched by one profile"
    );
    assert!(c.profile_for("docs/b.md").unwrap().is_some());
}

#[test]
fn recommended_and_starter() {
    let p = Profile::recommended("pfm-smart").unwrap();
    assert_eq!(p.checks, [Check::Source, Check::Html]);
    assert_eq!((p.wrap, p.columns), (Wrap::Preserve, 72));
    assert!(p.reader.is_pfm() && !p.reader.has(Extension::Smart));
    assert!(p.reading().has(Extension::TableSyntax) && p.writing().has(Extension::TableSyntax));
    assert_eq!(
        Profile::recommended("markdown").unwrap_err().kind,
        ErrorKind::Refused
    );
    let c = parse(pandablack::STARTER_CONFIG).unwrap();
    assert_eq!(c.profiles[0].from, "pfm-smart");
}
