//! `.panblack.yaml`: a list of profiles, read as panblack reads it, and
//! refused where pandablack cannot honour it.

use std::fmt;

use pandadown::{Extension, Extensions, Wrap};

use crate::glob::{Exclude, excluded_on_the_way};
use crate::normalize::Normalization;
use crate::yaml::{self, Node, Value};

/// A check: what the original and the formatted text must render the
/// same as.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Check {
    /// The profile's own writer: a second run changes nothing.
    Source,
    /// pandadown's HTML (pandoc's), with the metadata.
    Html,
}

impl Check {
    pub fn name(self) -> &'static str {
        match self {
            Check::Source => "source",
            Check::Html => "html",
        }
    }
}

/// How raw content (HTML, TeX, `{=format}`) is written back.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Raw {
    /// As the writer can write it natively where that reads back alone,
    /// else in the attribute form.
    Native,
    /// Every raw element in the attribute form.
    Attribute,
    /// Native; if any raw element does not come back, the whole file's in
    /// the attribute form.
    Auto,
}

impl Raw {
    pub fn name(self) -> &'static str {
        match self {
            Raw::Native => "native",
            Raw::Attribute => "attribute",
            Raw::Auto => "auto",
        }
    }
}

/// The line endings written (`eol`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Eol {
    Lf,
    Crlf,
    /// The platform's: CRLF on Windows, else LF (decided when the library
    /// is built). Only where a profile asks for it: without `eol`, LF
    /// everywhere.
    Native,
}

impl Eol {
    /// Does it write CRLF?
    pub fn crlf(self) -> bool {
        match self {
            Eol::Lf => false,
            Eol::Crlf => true,
            Eol::Native => cfg!(windows),
        }
    }
}

/// A profile: which files, and how they are formatted.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Profile {
    /// Its place in the configuration, from 1.
    pub number: usize,
    /// Files and folders, relative to the configuration's folder, as
    /// written.
    pub paths: Vec<String>,
    /// The extensions of the files taken from a folder (without the dot).
    pub exts: Vec<String>,
    pub excludes: Vec<Exclude>,
    /// All must pass; none accepts anything.
    pub checks: Vec<Check>,
    pub normalize: Vec<Normalization>,
    pub raw: Raw,
    /// Commands for the command line tool to run on each accepted file
    /// (`{path}` replaced); never run by the library.
    pub hooks: Vec<Vec<String>>,
    /// The reading, as written (`gfm-smart`).
    pub from: String,
    /// The writing, as written (`from` if not given).
    pub to: String,
    /// `from`'s extensions, as written (reading adds pfm's source_syntax
    /// and table_syntax: [`Profile::reading`]).
    pub reader: Extensions,
    /// `to`'s extensions, as written ([`Profile::writing`]).
    pub writer: Extensions,
    pub wrap: Wrap,
    pub columns: usize,
    pub tab_stop: usize,
    pub eol: Eol,
}

/// The keys of a profile.
const PROFILE_KEYS: [&str; 10] = [
    "paths",
    "exts",
    "excludes",
    "check",
    "normalize",
    "raw",
    "defaults",
    "pandoc",
    "ipynb",
    "hooks",
];

/// The pandoc options a profile may set (panblack's list): what changes
/// how the source is read, or how the writer spells the document.
const PANDOC_KEYS: [&str; 14] = [
    "from",
    "reader",
    "columns",
    "tab-stop",
    "indented-code-classes",
    "abbreviations",
    "to",
    "writer",
    "wrap",
    "markdown-headings",
    "reference-links",
    "reference-location",
    "ascii",
    "eol",
];

/// The readings pandablack has.
const FORMATS: &str = "commonmark, commonmark_x, gfm and pfm";

/// The second and third lines of a refusal.
const PANBLACK: &str =
    "Format these files with panblack (https://github.com/ickc/panblack), which runs pandoc.";

/// What `pandablack init` prints: a profile for pfm.
pub const STARTER_CONFIG: &str = "\
# pandablack (and panblack) config: a list of profiles; each file is
# formatted by the one profile whose paths, exts and excludes match it.
- paths: [.]
  exts: [md, markdown]
  # A file is written only if it renders the same before and after for
  # every check. `source` means a second run changes nothing.
  check: [source, html]
  pandoc:
    from: pfm-smart
    wrap: preserve
    columns: 72
";

/// Why a configuration was not taken.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct ConfigError {
    pub kind: ErrorKind,
    /// The profile it is about, from 1.
    pub profile: Option<usize>,
    message: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ErrorKind {
    /// Not YAML, or not a configuration (an unknown key, a wrong value):
    /// panblack would not take it either.
    Invalid,
    /// A profile panblack takes but pandablack cannot honour (pandoc's
    /// markdown, notebooks, a check or an option pandadown does not
    /// have): the message sends the person to panblack.
    Refused,
}

impl ConfigError {
    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ConfigError {}

/// A path that more than one profile covers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Overlap {
    pub path: String,
    /// The profiles' numbers.
    pub profiles: Vec<usize>,
}

impl fmt::Display for Overlap {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let ns: Vec<String> = self.profiles.iter().map(|n| n.to_string()).collect();
        write!(
            f,
            "{}: matched by profiles {}; a file must be matched by one profile",
            self.path,
            ns.join(" and ")
        )
    }
}

impl std::error::Error for Overlap {}

/// A parsed configuration.
#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub profiles: Vec<Profile>,
}

impl Config {
    /// Parse a configuration's text. `name` is how messages name the file
    /// (`.panblack.yaml`); `read` gives a `defaults:` file's text from its
    /// path as written (relative to the configuration's folder), or why it
    /// cannot. The whole configuration is checked: the first profile that
    /// cannot be honoured is the error.
    pub fn parse(
        text: &str,
        name: &str,
        read: &mut dyn FnMut(&str) -> Result<String, String>,
    ) -> Result<Config, ConfigError> {
        let invalid = |message: String| ConfigError {
            kind: ErrorKind::Invalid,
            profile: None,
            message: format!("{name}: {message}"),
        };
        let root = yaml::parse(text).map_err(invalid)?;
        let items = match root {
            None => Vec::new(),
            Some(Node {
                value: Value::Seq(xs),
                ..
            }) => xs,
            Some(n) => {
                return Err(invalid(format!(
                    "expected a list of profiles, not {}",
                    n.value.kind()
                )));
            }
        };
        let mut profiles = Vec::with_capacity(items.len());
        for (i, node) in items.into_iter().enumerate() {
            profiles.push(profile(i + 1, node, name, read)?);
        }
        Ok(Config { profiles })
    }

    /// The profile that covers a file, given by its path relative to the
    /// configuration's folder (`/` between folders; `./` allowed): one
    /// whose `paths` lists the file, or lists a folder it is in with an
    /// extension of `exts` and nothing on the way `excludes`. `None` if no
    /// profile does (or the path leaves the folder); an error if several
    /// do. Which files a folder holds (git's list) is the caller's.
    pub fn profile_for(&self, path: &str) -> Result<Option<&Profile>, Overlap> {
        let Some(parts) = components(path) else {
            return Ok(None);
        };
        let hits: Vec<&Profile> = self.profiles.iter().filter(|p| p.covers(&parts)).collect();
        match hits.as_slice() {
            [] => Ok(None),
            [p] => Ok(Some(p)),
            _ => Err(Overlap {
                path: path.to_owned(),
                profiles: hits.iter().map(|p| p.number).collect(),
            }),
        }
    }
}

/// A path's components, `.` and empty ones dropped; `None` if it goes up
/// (`..`) or is absolute.
fn components(path: &str) -> Option<Vec<&str>> {
    if path.starts_with('/') {
        return None;
    }
    let mut out = Vec::new();
    for c in path.split('/') {
        match c {
            "" | "." => {}
            ".." => return None,
            c => out.push(c),
        }
    }
    Some(out)
}

/// pfm's extensions with source_syntax and table_syntax on; the others' as
/// they are.
fn with_source(e: Extensions) -> Extensions {
    match e.is_pfm() {
        true => e.with(Extension::SourceSyntax).with(Extension::TableSyntax),
        false => e,
    }
}

impl Profile {
    /// The profile for a file without a configuration (pandablack's
    /// recommended settings): `check: [source, html]`, `wrap: preserve`,
    /// `columns: 72`, the default normalizations, raw content native, reading
    /// `from` (a pandadown format such as `pfm-smart`).
    pub fn recommended(from: &str) -> Result<Profile, ConfigError> {
        let text = format!(
            "- paths: [.]\n  check: [source, html]\n  pandoc:\n    from: {from:?}\n    wrap: preserve\n    columns: 72\n"
        );
        let mut read = |_: &str| Err(String::new());
        let mut c = Config::parse(&text, "(recommended)", &mut read)?;
        Ok(c.profiles.remove(0))
    }

    /// Does it cover a file (its path's components)?
    fn covers(&self, parts: &[&str]) -> bool {
        fn listed(p: &str) -> Vec<&str> {
            components(p).unwrap_or_default()
        }
        if self.paths.iter().any(|p| listed(p) == parts) {
            return true;
        }
        let Some(name) = parts.last() else {
            return false;
        };
        let ext = name.rfind('.').map(|k| &name[k + 1..]);
        if !ext.is_some_and(|e| self.exts.iter().any(|x| x == e)) {
            return false;
        }
        let under = self.paths.iter().any(|p| {
            let dir = listed(p);
            dir.len() < parts.len() && parts.starts_with(&dir)
        });
        under && !excluded_on_the_way(&self.excludes, parts)
    }

    /// The extensions to read with: the profile's, and in pfm pandadown's
    /// source_syntax, so that notes, reference links and examples keep
    /// their labels, and table_syntax, so that a table keeps the syntax it
    /// was written in (a grid table that fits a pipe table stays a grid
    /// table). Both readings of the guard have them.
    pub fn reading(&self) -> Extensions {
        with_source(self.reader)
    }

    /// The extensions to write with: the profile's, and in pfm
    /// source_syntax and table_syntax (as [`Profile::reading`]).
    pub fn writing(&self) -> Extensions {
        with_source(self.writer)
    }

    /// The options to read with (with [`Profile::reading`]).
    pub fn read_options(&self) -> pandadown::Options {
        let mut o = pandadown::Options::new(self.reading());
        o.tab_stop = self.tab_stop;
        o.columns = self.columns;
        o
    }

    /// The options to write with.
    pub fn write_options(&self) -> pandadown::WriteOptions {
        pandadown::WriteOptions {
            wrap: self.wrap,
            columns: self.columns,
        }
    }
}

/// Reading one profile: where messages say it is, and how they refuse.
struct Ctx<'a> {
    name: &'a str,
    number: usize,
    /// `(paths: [a, b])`
    paths: String,
    /// Does it read pfm? (Then panblack cannot format it either, and
    /// nothing is sent to panblack.)
    pfm: bool,
}

impl Ctx<'_> {
    fn invalid(&self, message: impl fmt::Display) -> ConfigError {
        ConfigError {
            kind: ErrorKind::Invalid,
            profile: Some(self.number),
            message: format!("{}: profile {}: {message}", self.name, self.number),
        }
    }

    /// What pandablack cannot honour: for panblack's readings, sent to
    /// panblack.
    fn refuse(&self, why: impl fmt::Display) -> ConfigError {
        if self.pfm {
            return ConfigError {
                kind: ErrorKind::Refused,
                profile: Some(self.number),
                message: format!(
                    "{}, profile {} ({}): {why}\n  pandablack formats {FORMATS}.",
                    self.name, self.number, self.paths
                ),
            };
        }
        ConfigError {
            kind: ErrorKind::Refused,
            profile: Some(self.number),
            message: format!(
                "{}, profile {} ({}): {why}\n  {PANBLACK}\n  pandablack formats {FORMATS}.",
                self.name, self.number, self.paths
            ),
        }
    }
}

fn unknown_keys(kvs: &[(String, Node)], allowed: &[&str], what: &str) -> Result<(), String> {
    let unknown: Vec<&str> = kvs
        .iter()
        .map(|(k, _)| k.as_str())
        .filter(|k| !allowed.contains(k))
        .collect();
    if unknown.is_empty() {
        return Ok(());
    }
    Err(format!(
        "{what}unsupported key(s) {}; expected one of {}",
        unknown.join(", "),
        allowed.join(", ")
    ))
}

fn strings(node: &Node, key: &str) -> Result<Vec<String>, String> {
    let Value::Seq(xs) = &node.value else {
        return Err(format!(
            "{key}: expected a list of strings, not {} (line {})",
            node.value.kind(),
            node.line
        ));
    };
    xs.iter()
        .map(|x| {
            scalar_string(x).ok_or_else(|| {
                format!(
                    "{key}: expected a list of strings, found {} (line {})",
                    x.value.kind(),
                    x.line
                )
            })
        })
        .collect()
}

/// A scalar as a string (`exts: [md, 1]` has a number; YAML's types are
/// not the person's intent).
fn scalar_string(x: &Node) -> Option<String> {
    match &x.value {
        Value::Str(s) => Some(s.clone()),
        Value::Int(i) => Some(i.to_string()),
        Value::Float(f) => Some(f.clone()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

fn string(node: &Node, key: &str) -> Result<String, String> {
    scalar_string(node).ok_or_else(|| {
        format!(
            "{key}: expected a string, not {} (line {})",
            node.value.kind(),
            node.line
        )
    })
}

fn profile(
    number: usize,
    node: Node,
    name: &str,
    read: &mut dyn FnMut(&str) -> Result<String, String>,
) -> Result<Profile, ConfigError> {
    let mut cx = Ctx {
        name,
        number,
        paths: "paths: []".into(),
        pfm: false,
    };
    let Value::Map(kvs) = node.value else {
        return Err(cx.invalid(format!("expected a mapping, not {}", node.value.kind())));
    };
    unknown_keys(&kvs, &PROFILE_KEYS, "").map_err(|e| cx.invalid(e))?;
    let get = |k: &str| kvs.iter().find(|(x, _)| x == k).map(|(_, v)| v);
    let list = |k: &str, default: &[&str]| -> Result<Vec<String>, ConfigError> {
        match get(k) {
            None => Ok(default.iter().map(|s| s.to_string()).collect()),
            Some(n) => strings(n, k).map_err(|e| cx.invalid(e)),
        }
    };
    let paths = list("paths", &[])?;
    let exts = list("exts", &["md", "markdown"])?;
    let excludes_raw = list("excludes", &[".git/", ".pytest_cache/"])?;
    let checks_raw = list("check", &["source"])?;
    let normalize_raw = get("normalize")
        .map(|n| strings(n, "normalize"))
        .transpose()
        .map_err(|e| cx.invalid(e))?;
    let raw_name = get("raw")
        .map(|n| string(n, "raw"))
        .transpose()
        .map_err(|e| cx.invalid(e))?;
    let defaults = get("defaults")
        .map(|n| string(n, "defaults"))
        .transpose()
        .map_err(|e| cx.invalid(e))?;
    let mut hooks = Vec::new();
    if let Some(n) = get("hooks") {
        let Value::Seq(xs) = &n.value else {
            return Err(cx.invalid(format!(
                "hooks: expected a list of commands, not {} (line {})",
                n.value.kind(),
                n.line
            )));
        };
        for x in xs {
            let argv = strings(x, "hooks").map_err(|e| cx.invalid(e))?;
            if argv.is_empty() {
                return Err(cx.invalid("hooks: a command can't be empty"));
            }
            hooks.push(argv);
        }
    }
    cx.paths = format!("paths: [{}]", paths.join(", "));

    // pandoc's options: the defaults file's, then the inline ones over them
    let mut options: Vec<(String, Node)> = Vec::new();
    let add = |kvs: Vec<(String, Node)>, what: &str, options: &mut Vec<(String, Node)>| {
        unknown_keys(&kvs, &PANDOC_KEYS, what)?;
        // (reader and writer are pandoc's other names for from and to)
        let canonical = |k: &str| match k {
            "reader" => "from".to_owned(),
            "writer" => "to".to_owned(),
            k => k.to_owned(),
        };
        let mut seen: Vec<String> = Vec::new();
        for (k, v) in kvs {
            let k = canonical(&k);
            if seen.contains(&k) {
                return Err(format!(
                    "{what}{k} is given twice (as from and reader, or to and writer)"
                ));
            }
            seen.push(k.clone());
            options.retain(|(x, _)| *x != k);
            options.push((k, v));
        }
        Ok::<(), String>(())
    };
    if let Some(path) = &defaults {
        let text = read(path).map_err(|e| cx.invalid(format!("defaults: {path}: {e}")))?;
        let node = yaml::parse(&text).map_err(|e| cx.invalid(format!("defaults: {path}: {e}")))?;
        let kvs = match node {
            None => Vec::new(),
            Some(Node {
                value: Value::Map(kvs),
                ..
            }) => kvs,
            Some(n) => {
                return Err(cx.invalid(format!(
                    "defaults: {path}: expected a pandoc defaults file (a mapping), not {}",
                    n.value.kind()
                )));
            }
        };
        add(kvs, &format!("defaults: {path}: "), &mut options).map_err(|e| cx.invalid(e))?;
    }
    if let Some(n) = get("pandoc") {
        let Value::Map(kvs) = &n.value else {
            return Err(cx.invalid(format!(
                "pandoc: expected a mapping, not {} (line {})",
                n.value.kind(),
                n.line
            )));
        };
        add(kvs.clone(), "pandoc: ", &mut options).map_err(|e| cx.invalid(e))?;
    }
    let opt = |k: &str| options.iter().find(|(x, _)| x == k).map(|(_, v)| v);

    // the reading first: what is refused depends on it
    let from = opt("from")
        .map(|n| string(n, "pandoc: from"))
        .transpose()
        .map_err(|e| cx.invalid(e))?;
    let from_given = from.is_some();
    let from = from.unwrap_or_else(|| "markdown".into());
    let base = |f: &str| f[..f.find(['+', '-']).unwrap_or(f.len())].to_owned();
    let from_base = base(&from);
    cx.pfm = from_base == "pfm";
    let cx = cx;
    let opt_string = |k: &str| {
        opt(k)
            .map(|n| string(n, &format!("pandoc: {k}")))
            .transpose()
            .map_err(|e| cx.invalid(e))
    };
    if from_base.starts_with("markdown") {
        return Err(cx.refuse(if from_given {
            format!("from: {from_base} is pandoc's markdown, which only pandoc reads.")
        } else {
            "from is not set, so it is pandoc's default, markdown, which only pandoc reads."
                .to_owned()
        }));
    }
    let ext_error = |key: &str, spec: &str, e: pandadown::FormatError| match e {
        pandadown::FormatError::UnknownFormat(f) => {
            cx.refuse(format!("{key}: {f} is not a format pandablack reads."))
        }
        pandadown::FormatError::UnknownExtension(x) => cx.refuse(format!(
            "{key}: {spec}: pandadown does not know the extension {x}."
        )),
        e => cx.refuse(format!("{key}: {spec}: {e}.")),
    };
    let reader = Extensions::from_format(&from).map_err(|e| ext_error("from", &from, e))?;
    if reader.has(Extension::Sourcepos) {
        return Err(cx.refuse(format!(
            "from: {from}: pandadown does not read with sourcepos."
        )));
    }
    let to = opt_string("to")?.unwrap_or_else(|| from.clone());
    if base(&to) != from_base {
        return Err(cx.invalid(format!(
            "pandoc: to: {to} must be from's format ({from_base}), with other extensions if any"
        )));
    }
    let writer = Extensions::from_format(&to).map_err(|e| ext_error("to", &to, e))?;
    // pandadown's source_syntax and table_syntax are pandablack's own
    // (`Profile::reading`), not names a configuration gives: panblack's
    // pandoc has neither
    for (key, spec) in [("from", &from), ("to", &to)] {
        for (name, what) in [
            (
                "source_syntax",
                "notes, links and examples keep their labels",
            ),
            ("table_syntax", "a table keeps the syntax it was written in"),
        ] {
            if cx.pfm && spec.contains(name) {
                return Err(cx.invalid(format!(
                    "pandoc: {key}: {spec}: {name} is pandablack's own, always on for pfm ({what}); leave it out"
                )));
            }
        }
    }

    // notebooks
    if get("ipynb").is_some() {
        return Err(cx.refuse("ipynb: is for notebooks, which pandablack does not format."));
    }
    if exts.iter().any(|e| e == "ipynb") || paths.iter().any(|p| p.ends_with(".ipynb")) {
        return Err(cx.refuse("it takes notebooks (.ipynb), which pandablack does not format."));
    }

    let mut checks = Vec::new();
    for c in &checks_raw {
        let check = match c.as_str() {
            "source" => Check::Source,
            "html" | "html5" => Check::Html,
            _ => {
                return Err(cx.refuse(format!(
                    "check: {c} renders with pandoc's {} writer, which pandablack does not have (its checks: source, html).",
                    base(c)
                )));
            }
        };
        if !checks.contains(&check) {
            checks.push(check);
        }
    }

    let widths_stated = reader.is_pfm() && reader.has(Extension::TableWidthAttributes);
    let normalize = match normalize_raw {
        // pfm's writer writes back what the others would drop: nothing
        // the text has is lost unless the profile asks for it
        // (a grid table's widths, where nothing states them, are its
        // dashes', which are drawn again)
        None if widths_stated => vec![Normalization::DivBareText],
        None if reader.is_pfm() => vec![Normalization::TableWidths, Normalization::DivBareText],
        None => Normalization::ALL.to_vec(),
        Some(names) => {
            let mut ns = Vec::new();
            for n in &names {
                let Some(x) = Normalization::from_name(n) else {
                    let all: Vec<&str> = Normalization::ALL.iter().map(|n| n.name()).collect();
                    return Err(cx.invalid(format!(
                        "unknown normalization {n:?}; expected one of {}",
                        all.join(", ")
                    )));
                };
                if x == Normalization::TableWidths && widths_stated {
                    return Err(cx.refuse(
                        "normalize: table-widths would delete the widths that pfm's table_width_attributes states in tables' captions; leave it out, or read with pfm-table_width_attributes.",
                    ));
                }
                if !ns.contains(&x) {
                    ns.push(x);
                }
            }
            ns
        }
    };

    let raw = match raw_name.as_deref() {
        None | Some("native") => Raw::Native,
        Some("attribute") => Raw::Attribute,
        Some("auto") => Raw::Auto,
        Some("pandoc") => {
            return Err(cx.refuse(
                "raw: pandoc leaves raw content to pandoc's markdown writer, which pandablack does not have.",
            ));
        }
        Some(x) => {
            return Err(cx.invalid(format!(
                "raw: unknown syntax {x:?}; expected one of native, attribute, auto, pandoc"
            )));
        }
    };

    let excludes = excludes_raw
        .iter()
        .map(|e| Exclude::new(e))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| cx.invalid(e))?;

    // the rest of pandoc's options
    let int = |k: &str, default: i64, min: i64| -> Result<usize, ConfigError> {
        match opt(k) {
            None => Ok(default as usize),
            Some(Node {
                value: Value::Int(i),
                ..
            }) if *i >= min => Ok(*i as usize),
            Some(n) => Err(cx.invalid(format!(
                "pandoc: {k}: expected an integer of at least {min} (line {})",
                n.line
            ))),
        }
    };
    let columns = int("columns", 72, 1)?;
    let tab_stop = int("tab-stop", 4, 0)?;
    let wrap = match opt_string("wrap")?.as_deref() {
        None | Some("auto") => Wrap::Auto,
        Some("none") => Wrap::None,
        Some("preserve") => Wrap::Preserve,
        Some(w) => {
            return Err(cx.invalid(format!(
                "pandoc: wrap: {w:?}; expected one of auto, none, preserve"
            )));
        }
    };
    let eol = match opt_string("eol")?.as_deref() {
        // (not the platform's by default: one file, one result anywhere)
        None | Some("lf") => Eol::Lf,
        Some("native") => Eol::Native,
        Some("crlf") => Eol::Crlf,
        Some(e) => {
            return Err(cx.invalid(format!(
                "pandoc: eol: {e:?}; expected one of lf, crlf, native"
            )));
        }
    };
    // pandoc's writer options pandadown's writer does not have: their
    // defaults are what it does anyway
    let writer_option = |k: &str, ok: &dyn Fn(&Value) -> bool, does: &str| match opt(k) {
        Some(n) if !ok(&n.value) => Err(cx.refuse(format!(
            "pandoc: {k}: pandadown's writer has no such option; it {does}."
        ))),
        _ => Ok(()),
    };
    let is_str = |s: &'static str| move |v: &Value| *v == Value::Str(s.into());
    writer_option(
        "markdown-headings",
        &is_str("atx"),
        "writes ATX headings (`#`)",
    )?;
    writer_option(
        "reference-links",
        &|v| *v == Value::Bool(false),
        "writes inline links",
    )?;
    writer_option(
        "reference-location",
        &is_str("document"),
        "writes notes at the end of the document",
    )?;
    writer_option(
        "ascii",
        &|v| *v == Value::Bool(false),
        "writes characters as they are",
    )?;
    if let Some(n) = opt("indented-code-classes")
        && !matches!(&n.value, Value::Seq(xs) if xs.is_empty())
    {
        return Err(
            cx.refuse("pandoc: indented-code-classes: pandadown's reader has no such option.")
        );
    }
    if opt("abbreviations").is_some() {
        return Err(cx.refuse(
            "pandoc: abbreviations: pandadown's reader takes smart's abbreviations from its own list, not from a file.",
        ));
    }

    Ok(Profile {
        number,
        paths,
        exts,
        excludes,
        checks,
        normalize,
        raw,
        hooks,
        from,
        to,
        reader,
        writer,
        wrap,
        columns,
        tab_stop,
        eol,
    })
}
