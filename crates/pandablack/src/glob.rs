//! gitignore-style globs, as panblack's `excludes` are: a trailing `/`
//! matches directories only; a pattern with another `/` is anchored at the
//! configuration's folder and matches the whole relative path; any other
//! pattern matches a name at any depth. A wildcard matches a leading dot.
//!
//! In a pattern: `*` is any characters but `/`, `?` one character but
//! `/`, `[abc]`, `[a-z]`, `[!a]` (or `[^a]`) one of a set, `**/` any number
//! of folders, `**` elsewhere anything, `/` included; `\` quotes the next
//! character.

/// A compiled exclude.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Exclude {
    /// As written.
    pub pattern: String,
    dir_only: bool,
    anchored: bool,
    tokens: Vec<Token>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Token {
    Char(char),
    /// `?`
    One,
    /// `*`
    Star,
    /// `**/`: nothing, or folders each followed by `/`
    Folders,
    /// `**` elsewhere: anything
    All,
    /// `[...]`: the ranges, and whether it is negated
    Class(Vec<(char, char)>, bool),
}

impl Exclude {
    /// Compile a pattern; the error says why it is not one.
    pub fn new(pattern: &str) -> Result<Exclude, String> {
        let dir_only = pattern.ends_with('/');
        let body = pattern.trim_end_matches('/');
        let anchored = pattern.starts_with('/') || body.trim_start_matches('/').contains('/');
        let body = body.trim_start_matches('/');
        if body.is_empty() {
            return Err(format!("bad exclude {pattern:?}: an empty pattern"));
        }
        let cs: Vec<char> = body.chars().collect();
        let mut tokens = Vec::new();
        let mut i = 0;
        while i < cs.len() {
            match cs[i] {
                '\\' if i + 1 < cs.len() => {
                    tokens.push(Token::Char(cs[i + 1]));
                    i += 2;
                }
                '?' => {
                    tokens.push(Token::One);
                    i += 1;
                }
                '*' if cs.get(i + 1) == Some(&'*') => {
                    if cs.get(i + 2) == Some(&'/') {
                        tokens.push(Token::Folders);
                        i += 3;
                    } else {
                        tokens.push(Token::All);
                        i += 2;
                    }
                    while cs.get(i) == Some(&'*') {
                        i += 1;
                    }
                }
                '*' => {
                    tokens.push(Token::Star);
                    i += 1;
                }
                '[' => {
                    let mut j = i + 1;
                    let negated = matches!(cs.get(j), Some('!' | '^'));
                    if negated {
                        j += 1;
                    }
                    let mut ranges = Vec::new();
                    // a `]` first is a member
                    let mut first = true;
                    loop {
                        let Some(&c) = cs.get(j) else {
                            return Err(format!("bad exclude {pattern:?}: an unclosed `[`"));
                        };
                        if c == ']' && !first {
                            break;
                        }
                        first = false;
                        if cs.get(j + 1) == Some(&'-') && cs.get(j + 2).is_some_and(|&e| e != ']')
                        {
                            ranges.push((c, cs[j + 2]));
                            j += 3;
                        } else {
                            ranges.push((c, c));
                            j += 1;
                        }
                    }
                    tokens.push(Token::Class(ranges, negated));
                    i = j + 1;
                }
                c => {
                    tokens.push(Token::Char(c));
                    i += 1;
                }
            }
        }
        Ok(Exclude {
            pattern: pattern.to_owned(),
            dir_only,
            anchored,
            tokens,
        })
    }

    /// Does it exclude this entry: its path from the configuration's folder,
    /// in components, and whether it is a folder?
    pub fn excludes(&self, parts: &[&str], is_dir: bool) -> bool {
        if self.dir_only && !is_dir {
            return false;
        }
        if self.anchored {
            matches(&self.tokens, &parts.join("/"))
        } else {
            parts.last().is_some_and(|name| matches(&self.tokens, name))
        }
    }
}

/// Is a file, or a folder on the way to it, excluded?
pub(crate) fn excluded_on_the_way(excludes: &[Exclude], parts: &[&str]) -> bool {
    (1..parts.len()).any(|n| excludes.iter().any(|e| e.excludes(&parts[..n], true)))
        || excludes.iter().any(|e| e.excludes(parts, false))
}

/// The pattern against the text: a table of which pattern prefixes match
/// which text prefixes, row by row (time: the pattern's length times the
/// text's).
fn matches(tokens: &[Token], text: &str) -> bool {
    let t: Vec<char> = text.chars().collect();
    // can[j]: the first i tokens match t[..j]
    let mut can = vec![false; t.len() + 1];
    can[0] = true;
    for tok in tokens {
        let mut next = vec![false; t.len() + 1];
        match tok {
            Token::Star | Token::All => {
                let mut on = false;
                for j in 0..=t.len() {
                    if can[j] {
                        on = true;
                    }
                    next[j] = on;
                    // (a `*` stops at a `/`)
                    if *tok == Token::Star && j < t.len() && t[j] == '/' {
                        on = false;
                    }
                }
            }
            Token::Folders => {
                // nothing, or up to and including any later `/`
                let mut on = false;
                for j in 0..=t.len() {
                    if can[j] {
                        next[j] = true;
                        on = true;
                    }
                    if on && j > 0 && t[j - 1] == '/' {
                        next[j] = true;
                    }
                }
            }
            _ => {
                for j in 0..t.len() {
                    if can[j] && one(tok, t[j]) {
                        next[j + 1] = true;
                    }
                }
            }
        }
        can = next;
    }
    can[t.len()]
}

fn one(tok: &Token, c: char) -> bool {
    match tok {
        Token::Char(x) => *x == c,
        Token::One => c != '/',
        Token::Class(ranges, negated) => {
            c != '/' && ranges.iter().any(|&(a, b)| a <= c && c <= b) != *negated
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ex(p: &str, path: &str, is_dir: bool) -> bool {
        let parts: Vec<&str> = path.split('/').collect();
        Exclude::new(p).unwrap().excludes(&parts, is_dir)
    }

    #[test]
    fn names_at_any_depth() {
        assert!(ex("*.tmp.md", "a/b/x.tmp.md", false));
        assert!(ex("draft.md", "draft.md", false));
        assert!(ex("draft.md", "posts/draft.md", false));
        assert!(!ex("draft.md", "posts/draft.md.bak", false));
        // a wildcard matches a leading dot
        assert!(ex("*", ".hidden.md", false));
        assert!(ex("?a.md", ".a.md", false));
    }

    #[test]
    fn folders_only() {
        assert!(ex(".git/", ".git", true));
        assert!(!ex(".git/", ".git", false));
        assert!(ex("build/", "a/build", true));
    }

    #[test]
    fn anchored() {
        assert!(ex("docs/old", "docs/old", true));
        assert!(!ex("docs/old", "x/docs/old", true));
        assert!(ex("/notes.md", "notes.md", false));
        assert!(!ex("/notes.md", "a/notes.md", false));
        assert!(ex("docs/*.md", "docs/a.md", false));
        assert!(!ex("docs/*.md", "docs/sub/a.md", false));
        assert!(ex("docs/**/a.md", "docs/a.md", false));
        assert!(ex("docs/**/a.md", "docs/x/y/a.md", false));
        assert!(ex("docs/**", "docs/x/y/a.md", false));
    }

    #[test]
    fn classes_and_quotes() {
        assert!(ex("[ab].md", "a.md", false));
        assert!(!ex("[!ab].md", "a.md", false));
        assert!(ex("[a-c]x", "bx", false));
        assert!(ex("\\*.md", "*.md", false));
        assert!(!ex("\\*.md", "a.md", false));
        assert!(Exclude::new("[ab").is_err());
        assert!(Exclude::new("/").is_err());
    }

    #[test]
    fn on_the_way() {
        let exs = [Exclude::new(".pytest_cache/").unwrap()];
        assert!(excluded_on_the_way(&exs, &["a", ".pytest_cache", "x.md"]));
        assert!(!excluded_on_the_way(&exs, &["a", "x.md"]));
    }
}
