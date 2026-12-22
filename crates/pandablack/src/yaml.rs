//! YAML 1.2 (saphyr-parser's events) into values, as the configuration
//! needs them: the core schema's scalars, sequences, mappings with string
//! keys, each value with its line. Aliases are copied, within a limit.

use saphyr_parser::{Event, Parser, ScalarStyle, ScanError, Span};

/// A YAML value and the line (from 1) it starts on.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Node {
    pub value: Value,
    pub line: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Value {
    Null,
    Bool(bool),
    Int(i64),
    /// A float, as written.
    Float(String),
    Str(String),
    Seq(Vec<Node>),
    /// In the order written; keys are unique.
    Map(Vec<(String, Node)>),
}

impl Value {
    /// What the value is, for messages.
    pub fn kind(&self) -> &'static str {
        match self {
            Value::Null => "null",
            Value::Bool(_) => "a boolean",
            Value::Int(_) => "an integer",
            Value::Float(_) => "a number",
            Value::Str(_) => "a string",
            Value::Seq(_) => "a list",
            Value::Map(_) => "a mapping",
        }
    }
}

/// What YAML's aliases may add, in nodes: ten lines of ten aliases, each
/// to the line before, would be 10^10 nodes from 500 bytes.
const ALIAS_LIMIT: usize = 100_000;

/// How deep values may nest (a configuration needs four levels).
const DEPTH_LIMIT: usize = 64;

/// Parse a YAML document: `Ok(None)` for an empty one; the error is a
/// message with its line and column.
pub(crate) fn parse(text: &str) -> Result<Option<Node>, String> {
    let mut events = Vec::new();
    for ev in Parser::new_from_str(text) {
        let (ev, span) = ev.map_err(|e| scan_error(&e))?;
        events.push((ev, span));
    }
    let mut r = Reader {
        events: events.into_iter().peekable(),
        anchors: Vec::new(),
        left: ALIAS_LIMIT,
    };
    loop {
        match r.events.next() {
            Some((Event::DocumentStart(_), _)) => break,
            Some((Event::StreamStart | Event::Nothing, _)) => {}
            _ => return Ok(None),
        }
    }
    if matches!(r.events.peek(), Some((Event::DocumentEnd, _)) | None) {
        return Ok(None);
    }
    let node = r.node(0)?;
    // a second document is an error, as for pandoc's reader
    for (ev, span) in r.events.by_ref() {
        if let Event::DocumentStart(_) = ev {
            return Err(format!(
                "line {}: more than one YAML document",
                span.start.line()
            ));
        }
    }
    Ok(Some(node))
}

fn scan_error(e: &ScanError) -> String {
    format!(
        "line {}, column {}: {}",
        e.marker().line(),
        e.marker().col() + 1,
        e.info()
    )
}

/// Do two texts say the same to a YAML reader, so that writing the one as
/// the other changes its layout only: the same values, of the same types,
/// under the same keys in the same order; and has the first no comment, no
/// anchor, no tag and no quoted date, which the second would lose?
pub(crate) fn same_but_layout(old: &str, new: &str) -> bool {
    let bare = match has_extras(old) {
        Ok(extras) => !extras,
        Err(_) => false,
    };
    let same = |a: &Option<Node>, b: &Option<Node>| match (a, b) {
        (Some(a), Some(b)) => same_value(&a.value, &b.value),
        (None, None) => true,
        _ => false,
    };
    bare && matches!((parse(old), parse(new)), (Ok(a), Ok(b)) if same(&a, &b))
}

fn same_value(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Seq(a), Value::Seq(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same_value(&a.value, &b.value))
        }
        (Value::Map(a), Value::Map(b)) => {
            a.len() == b.len()
                && a.iter()
                    .zip(b)
                    .all(|((j, a), (k, b))| j == k && same_value(&a.value, &b.value))
        }
        // (a final line ending is not in the metadata either)
        (Value::Str(a), Value::Str(b)) => a.trim_end_matches('\n') == b.trim_end_matches('\n'),
        (Value::Map(_) | Value::Seq(_), _) | (_, Value::Map(_) | Value::Seq(_)) => false,
        (a, b) => a == b,
    }
}

/// A date, which YAML 1.1's readers take for one, not for text, unless it
/// is quoted (`2026-12-22`, and with a time after it).
fn is_date(s: &str) -> bool {
    let mut parts = s.splitn(3, '-');
    let digits = |p: &str| p.bytes().all(|c| c.is_ascii_digit());
    let (y, m, d) = (parts.next(), parts.next(), parts.next());
    let day = |d: &str| {
        let n = d.bytes().take_while(u8::is_ascii_digit).count();
        (1..=2).contains(&n)
            && matches!(d.as_bytes().get(n), None | Some(b' ' | b'\t' | b'T' | b't'))
    };
    y.is_some_and(|y| y.len() == 4 && digits(y))
        && m.is_some_and(|m| (1..=2).contains(&m.len()) && digits(m))
        && d.is_some_and(day)
}

/// Has the YAML a comment, an anchor, an alias, a tag or a quoted date (the
/// writer takes its quotes off, as pandoc's does)? A comment is a
/// `#` first on a line or after white space, outside every scalar, as the
/// scanner finds them (a block scalar's span begins after its first line,
/// which may end in a comment).
fn has_extras(text: &str) -> Result<bool, ScanError> {
    let chars: Vec<char> = text.chars().collect();
    let mut at = 0;
    // is there a comment from `at` to `to`, which no scalar is in?
    let comment = |at: usize, to: usize| {
        (at..to.min(chars.len()))
            .any(|i| chars[i] == '#' && (i == 0 || chars[i - 1].is_whitespace()))
    };
    for ev in Parser::new_from_str(text) {
        let (ev, span) = ev?;
        match ev {
            Event::Alias(_) => return Ok(true),
            Event::SequenceStart(anchor, tag) | Event::MappingStart(anchor, tag)
                if anchor != 0 || tag.is_some() =>
            {
                return Ok(true);
            }
            Event::Scalar(s, style, anchor, tag) => {
                let quoted = matches!(style, ScalarStyle::SingleQuoted | ScalarStyle::DoubleQuoted);
                if anchor != 0 || tag.is_some() || quoted && is_date(&s) {
                    return Ok(true);
                }
                let (start, mut end) = (span.start.index(), span.end.index().min(chars.len()));
                if comment(at, start) {
                    return Ok(true);
                }
                if quoted {
                    // (a quoted scalar's span goes on after its quote)
                    end = end_of_quoted(&chars, start);
                }
                at = end.max(at);
            }
            _ => {}
        }
    }
    Ok(comment(at, chars.len()))
}

/// Where a quoted scalar that starts at `start` ends, after its quote.
fn end_of_quoted(chars: &[char], start: usize) -> usize {
    let Some(&quote) = chars.get(start) else {
        return start;
    };
    let mut i = start + 1;
    while i < chars.len() {
        match chars[i] {
            '\\' if quote == '"' => i += 1,
            c if c == quote && quote == '\'' && chars.get(i + 1) == Some(&'\'') => i += 1,
            c if c == quote => return i + 1,
            _ => {}
        }
        i += 1;
    }
    chars.len()
}

struct Reader<'a, I: Iterator<Item = (Event<'a>, Span)>> {
    events: std::iter::Peekable<I>,
    anchors: Vec<Option<Node>>,
    left: usize,
}

impl<'a, I: Iterator<Item = (Event<'a>, Span)>> Reader<'a, I> {
    fn anchor(&mut self, id: usize, node: &Node) {
        if id == 0 {
            return;
        }
        if self.anchors.len() <= id {
            self.anchors.resize(id + 1, None);
        }
        self.anchors[id] = Some(node.clone());
    }

    fn node(&mut self, depth: usize) -> Result<Node, String> {
        let Some((ev, span)) = self.events.next() else {
            return Err("unexpected end of YAML".into());
        };
        let line = span.start.line();
        if depth > DEPTH_LIMIT {
            return Err(format!("line {line}: values nested too deep"));
        }
        match ev {
            Event::Scalar(s, style, anchor, tag) => {
                let tag = tag.map(|t| {
                    let handle = if t.handle == "!!" {
                        "tag:yaml.org,2002:"
                    } else {
                        &t.handle
                    };
                    format!("{handle}{}", t.suffix)
                });
                let value = scalar(&s, style, tag.as_deref())
                    .ok_or_else(|| format!("line {line}: {s:?} is not of its tag's type"))?;
                let node = Node { value, line };
                self.anchor(anchor, &node);
                Ok(node)
            }
            Event::SequenceStart(anchor, _) => {
                let mut xs = Vec::new();
                loop {
                    if let Some((Event::SequenceEnd, _)) = self.events.peek() {
                        self.events.next();
                        break;
                    }
                    xs.push(self.node(depth + 1)?);
                }
                let node = Node {
                    value: Value::Seq(xs),
                    line,
                };
                self.anchor(anchor, &node);
                Ok(node)
            }
            Event::MappingStart(anchor, _) => {
                let mut kvs: Vec<(String, Node)> = Vec::new();
                loop {
                    if let Some((Event::MappingEnd, _)) = self.events.peek() {
                        self.events.next();
                        break;
                    }
                    let k = self.node(depth + 1)?;
                    let key = match k.value {
                        Value::Str(s) => s,
                        Value::Int(i) => i.to_string(),
                        Value::Float(f) => f,
                        Value::Bool(b) => b.to_string(),
                        Value::Null => "null".into(),
                        Value::Seq(_) | Value::Map(_) => {
                            return Err(format!("line {}: a key must be a string", k.line));
                        }
                    };
                    if kvs.iter().any(|(x, _)| *x == key) {
                        return Err(format!("line {}: duplicate key {key}", k.line));
                    }
                    let v = self.node(depth + 1)?;
                    kvs.push((key, v));
                }
                let node = Node {
                    value: Value::Map(kvs),
                    line,
                };
                self.anchor(anchor, &node);
                Ok(node)
            }
            Event::Alias(id) => {
                let node = self
                    .anchors
                    .get(id)
                    .and_then(Option::as_ref)
                    .ok_or_else(|| format!("line {line}: unknown alias"))?;
                let size = weight(&node.value);
                if size > self.left {
                    return Err(format!("line {line}: aliases add too much"));
                }
                self.left -= size;
                Ok(Node {
                    value: node.value.clone(),
                    line,
                })
            }
            _ => Err(format!("line {line}: unexpected YAML")),
        }
    }
}

fn weight(v: &Value) -> usize {
    match v {
        Value::Seq(xs) => 1 + xs.iter().map(|x| weight(&x.value)).sum::<usize>(),
        Value::Map(kvs) => 1 + kvs.iter().map(|(_, x)| 1 + weight(&x.value)).sum::<usize>(),
        _ => 1,
    }
}

/// A scalar under YAML 1.2's core schema (as pandoc 3.13 and later read
/// YAML): `yes` is a string; quoted scalars are strings.
fn scalar(s: &str, style: ScalarStyle, tag: Option<&str>) -> Option<Value> {
    match tag {
        Some("tag:yaml.org,2002:str") => return Some(Value::Str(s.into())),
        Some("tag:yaml.org,2002:int") => return int(s).map(Value::Int),
        Some("tag:yaml.org,2002:bool") => {
            return bool_(s).map(Value::Bool);
        }
        Some("tag:yaml.org,2002:null") => return Some(Value::Null),
        Some("tag:yaml.org,2002:float") => return float(s).then(|| Value::Float(s.into())),
        _ => {}
    }
    if style != ScalarStyle::Plain {
        return Some(Value::Str(s.into()));
    }
    Some(if matches!(s, "" | "~" | "null" | "Null" | "NULL") {
        Value::Null
    } else if let Some(b) = bool_(s) {
        Value::Bool(b)
    } else if let Some(i) = int(s) {
        Value::Int(i)
    } else if float(s) {
        Value::Float(s.into())
    } else {
        Value::Str(s.into())
    })
}

fn bool_(s: &str) -> Option<bool> {
    match s {
        "true" | "True" | "TRUE" => Some(true),
        "false" | "False" | "FALSE" => Some(false),
        _ => None,
    }
}

fn int(s: &str) -> Option<i64> {
    let digits = |t: &str, radix: u32| {
        !t.is_empty() && t.chars().all(|c| c.is_digit(radix)) && !t.starts_with(['+', '-'])
    };
    if let Some(h) = s.strip_prefix("0x") {
        return digits(h, 16).then(|| i64::from_str_radix(h, 16).ok())?;
    }
    if let Some(o) = s.strip_prefix("0o") {
        return digits(o, 8).then(|| i64::from_str_radix(o, 8).ok())?;
    }
    let body = s.strip_prefix(['+', '-']).unwrap_or(s);
    digits(body, 10).then(|| s.parse().ok())?
}

fn float(s: &str) -> bool {
    let body = s.strip_prefix(['+', '-']).unwrap_or(s);
    if matches!(body, ".inf" | ".Inf" | ".INF") || matches!(s, ".nan" | ".NaN" | ".NAN") {
        return true;
    }
    let (mantissa, exp) = match body.find(['e', 'E']) {
        Some(k) => (&body[..k], Some(&body[k + 1..])),
        None => (body, None),
    };
    let (int_part, frac) = match mantissa.find('.') {
        Some(k) => (&mantissa[..k], Some(&mantissa[k + 1..])),
        None => (mantissa, None),
    };
    let all_digits = |t: &str| t.bytes().all(|b| b.is_ascii_digit());
    let mantissa_ok = all_digits(int_part)
        && frac.is_none_or(all_digits)
        && (!int_part.is_empty() || frac.is_some_and(|f| !f.is_empty()));
    let exp_ok = exp.is_none_or(|e| {
        let e = e.strip_prefix(['+', '-']).unwrap_or(e);
        !e.is_empty() && all_digits(e)
    });
    mantissa_ok && exp_ok && (frac.is_some() || exp.is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(text: &str) -> Value {
        parse(text).unwrap().unwrap().value
    }

    #[test]
    fn core_schema() {
        assert_eq!(v("yes"), Value::Str("yes".into()));
        assert_eq!(v("true"), Value::Bool(true));
        assert_eq!(v("72"), Value::Int(72));
        assert_eq!(v("'72'"), Value::Str("72".into()));
        assert_eq!(v("1.5"), Value::Float("1.5".into()));
        assert_eq!(v("~"), Value::Null);
        assert_eq!(v("0x10"), Value::Int(16));
    }

    #[test]
    fn structure_and_lines() {
        let n = parse("- paths: [a, b]\n  exts: [md]\n").unwrap().unwrap();
        let Value::Seq(xs) = n.value else { panic!() };
        let Value::Map(kvs) = &xs[0].value else {
            panic!()
        };
        assert_eq!(kvs[0].0, "paths");
        assert_eq!(kvs[1].1.line, 2);
    }

    #[test]
    fn errors() {
        assert!(
            parse("a: 1\na: 2\n")
                .unwrap_err()
                .contains("duplicate key a")
        );
        assert!(parse("a: [1\n").unwrap_err().starts_with("line "));
        assert_eq!(parse("").unwrap(), None);
        assert_eq!(parse("# only a comment\n").unwrap(), None);
    }

    #[test]
    fn aliases_are_bounded() {
        let mut text = String::from("a0: &a0 [x, x, x, x, x, x, x, x, x, x]\n");
        for i in 1..10 {
            let p = i - 1;
            text.push_str(&format!(
                "a{i}: &a{i} [*a{p}, *a{p}, *a{p}, *a{p}, *a{p}, *a{p}, *a{p}, *a{p}, *a{p}, *a{p}]\n"
            ));
        }
        assert!(parse(&text).unwrap_err().contains("aliases add too much"));
        // an alias copies its anchor's value
        let Value::Map(kvs) = v("a: &x [1]\nb: *x\n") else {
            panic!()
        };
        let Value::Seq(xs) = &kvs[1].1.value else {
            panic!()
        };
        assert_eq!(xs[0].value, Value::Int(1));
        assert_eq!(v("!!str 72"), Value::Str("72".into()));
    }
}

#[cfg(test)]
mod layout {
    use super::{has_extras, same_but_layout};

    /// Comments, and what looks like one; each checked against its
    /// definition too: what is taken out and leaves the same values.
    #[test]
    fn comments() {
        let with = [
            "# a\nb: c\n",
            "b: c # d\n",
            "b: c\n# d\n",
            "b: | # d\n  c\n",
            "b: |\n  c\n# d\n",
            "b: |\n  c\n # d\n",
            "b: >-\n  c\n\n# d\ne: f\n",
            "b: [c, # d\n  e]\n",
            "b: \"c\" # d\n",
            "b: 'c'\t# d\n",
            "b:\n  - c\n  # d\n  - e\n",
            "b: ü # d\n",
            "b: # d\n  c\n",
            "# d\n",
        ];
        for t in with {
            assert_eq!(has_extras(t).ok(), Some(true), "{t:?}");
        }
        let without = [
            "b: c\n",
            "b: c#d\n",
            "b: \"c # d\"\n",
            "b: 'c # d'\n",
            "b: |\n  c # d\n  # e\n",
            "b: |\n  # e\n",
            "b: |\n\n  # e\nc: d\n",
            "b: >\n  ü\n  # e\n",
            "b: |2\n  # e\n",
            "b: \"c\n  # d\"\n",
            "http://a.b/#c: d#e\n",
            "",
        ];
        for t in without {
            assert_eq!(has_extras(t).ok(), Some(false), "{t:?}");
        }
        assert_eq!(has_extras("a: \"2026-12-22\"\n").ok(), Some(true));
        assert_eq!(
            has_extras("a: 2026-12-22\nb: '2026-12'\n").ok(),
            Some(false)
        );
        for t in ["a: &x b\nc: *x\n", "a: !!str 1\n", "a: &x [b]\n"] {
            assert_eq!(has_extras(t).ok(), Some(true), "{t:?}");
        }
    }

    #[test]
    fn layout() {
        for (a, b) in [
            ("a: [b, c]\n", "a:\n  - b\n  - c\n"),
            ("a: 'b'\n", "a: b\n"),
            ("a: \"b\n\n  \"\n", "a: |\n  b\n"),
            ("a: true\n", "a: true\n"),
            ("", ""),
        ] {
            assert!(same_but_layout(a, b), "{a:?} {b:?}");
        }
        for (a, b) in [
            ("a: 5\n", "a: \"5\"\n"),
            ("a: 2.0\n", "a: \"2\"\n"),
            ("a: b\\*\n", "a: b\\\\*\n"),
            ("a: b\nc_: d\n", "a: b\n"),
            ("a: b\nc: d\n", "c: d\na: b\n"),
            ("a: b # c\n", "a: b\n"),
        ] {
            assert!(!same_but_layout(a, b), "{a:?} {b:?}");
        }
    }
}
