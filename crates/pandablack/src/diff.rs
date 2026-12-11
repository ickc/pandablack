//! The changes from the original to the formatted text: word by word, as
//! edits for an editor ([`edits`]), and line by line, as a unified diff
//! ([`unified_diff`]).
//!
//! Both rest on one sequence diff ([`changes`]): the common start and end
//! trimmed; then the tokens that occur once on each side, in the same
//! order, as anchors (patience diff); between anchors, Myers's diff, the
//! smallest, while it costs at most [`MYERS_LIMIT`] differences, else the
//! stretch replaced whole. So the time is about linear in the texts
//! (patience's anchors need a sort), whatever they are; and the changes are
//! the smallest wherever formatting changed a few tokens between ones it
//! kept, which is nearly everywhere.

use std::collections::HashMap;
use std::hash::Hash;
use std::ops::Range;

/// A change: these bytes of the original are replaced by `text`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    pub range: Range<usize>,
    pub text: String,
}

/// Apply edits (in order, apart, as [`edits`] gives them) to a text.
pub fn apply(original: &str, edits: &[Edit]) -> String {
    let mut out = String::with_capacity(original.len());
    let mut at = 0;
    for e in edits {
        out.push_str(&original[at..e.range.start]);
        out.push_str(&e.text);
        at = e.range.end;
    }
    out.push_str(&original[at..]);
    out
}

/// The smallest changes from `old` to `new`, found word by word: each
/// replaces whole tokens (a word, a run of spaces, a line ending, a
/// punctuation character), in order and apart. Applied to `old`
/// ([`apply`]), they give `new`.
///
/// The words (all but white space) are aligned first, then what lies
/// between two aligned words, token by token: so a reflowed paragraph's
/// edits are the spaces and line endings that changed, and every word
/// stays where it was.
pub fn edits(old: &str, new: &str) -> Vec<Edit> {
    let a = tokens(old);
    let b = tokens(new);
    let ta: Vec<&str> = a.iter().map(|r| &old[r.clone()]).collect();
    let tb: Vec<&str> = b.iter().map(|r| &new[r.clone()]).collect();
    let space = |t: &&str| t.chars().all(char::is_whitespace);
    let wa: Vec<usize> = (0..ta.len()).filter(|&i| !space(&ta[i])).collect();
    let wb: Vec<usize> = (0..tb.len()).filter(|&i| !space(&tb[i])).collect();
    let words_a: Vec<&str> = wa.iter().map(|&i| ta[i]).collect();
    let words_b: Vec<&str> = wb.iter().map(|&i| tb[i]).collect();
    // the aligned words, as token places: those in no change
    let mut aligned: Vec<(usize, usize)> = Vec::new();
    let (mut i, mut j) = (0, 0);
    for (ra, rb) in changes(&words_a, &words_b) {
        while i < ra.start {
            aligned.push((wa[i], wb[j]));
            i += 1;
            j += 1;
        }
        i = ra.end;
        j = rb.end;
    }
    while i < wa.len() {
        aligned.push((wa[i], wb[j]));
        i += 1;
        j += 1;
    }
    // between aligned words (and the ends), the tokens
    let mut cs: Vec<(Range<usize>, Range<usize>)> = Vec::new();
    let (mut pa, mut pb) = (0, 0);
    for (x, y) in aligned.into_iter().chain([(ta.len(), tb.len())]) {
        if ta[pa..x] != tb[pb..y] {
            for (ra, rb) in changes(&ta[pa..x], &tb[pb..y]) {
                cs.push((pa + ra.start..pa + ra.end, pb + rb.start..pb + rb.end));
            }
        }
        pa = x + 1;
        pb = y + 1;
    }
    let at = |rs: &[Range<usize>], i: usize, len: usize| {
        if i < rs.len() { rs[i].start } else { len }
    };
    cs.into_iter()
        .map(|(ra, rb)| Edit {
            range: at(&a, ra.start, old.len())..at(&a, ra.end, old.len()),
            text: new[at(&b, rb.start, new.len())..at(&b, rb.end, new.len())].to_owned(),
        })
        .collect()
}

/// The tokens' byte ranges: a run of letters and digits, a run
/// of white space but line endings, a line ending, any other character.
fn tokens(s: &str) -> Vec<Range<usize>> {
    #[derive(PartialEq, Clone, Copy)]
    enum K {
        Word,
        Space,
        Other,
    }
    let kind = |c: char| {
        if c.is_alphanumeric() {
            K::Word
        } else if c.is_whitespace() && c != '\n' && c != '\r' {
            K::Space
        } else {
            K::Other
        }
    };
    let mut out: Vec<Range<usize>> = Vec::new();
    let mut prev: Option<K> = None;
    for (i, c) in s.char_indices() {
        let k = kind(c);
        let glue = prev == Some(k) && k != K::Other
            // (`\r\n` is one line ending)
            || c == '\n' && i > 0 && s.as_bytes()[i - 1] == b'\r';
        match out.last_mut() {
            Some(last) if glue => last.end = i + c.len_utf8(),
            _ => out.push(i..i + c.len_utf8()),
        }
        prev = Some(k);
    }
    out
}

/// A unified diff (as `diff -u` prints it: three lines of context), empty
/// when the texts are the same; a last line without a line ending is
/// marked so.
pub fn unified_diff(old_name: &str, new_name: &str, old: &str, new: &str) -> String {
    if old == new {
        return String::new();
    }
    let a: Vec<&str> = old.split_inclusive('\n').collect();
    let b: Vec<&str> = new.split_inclusive('\n').collect();
    let cs = changes(&a, &b);
    let mut out = format!("--- {old_name}\n+++ {new_name}\n");
    const CONTEXT: usize = 3;
    let mut i = 0;
    while i < cs.len() {
        // the changes that join into one hunk: context between them overlaps
        let mut j = i;
        while j + 1 < cs.len() && cs[j + 1].0.start - cs[j].0.end <= 2 * CONTEXT {
            j += 1;
        }
        let a0 = cs[i].0.start.saturating_sub(CONTEXT);
        let a1 = (cs[j].0.end + CONTEXT).min(a.len());
        // (the other side is offset by the same amount at a common line)
        let b0 = cs[i].1.start - (cs[i].0.start - a0);
        let b1 = cs[j].1.end + (a1 - cs[j].0.end);
        let range = |start: usize, len: usize| match len {
            0 => format!("{start},0"),
            1 => format!("{}", start + 1),
            _ => format!("{},{len}", start + 1),
        };
        out.push_str(&format!(
            "@@ -{} +{} @@\n",
            range(a0, a1 - a0),
            range(b0, b1 - b0)
        ));
        let line = |out: &mut String, mark: char, l: &str| {
            out.push(mark);
            out.push_str(l);
            if !l.ends_with('\n') {
                out.push_str("\n\\ No newline at end of file\n");
            }
        };
        let mut at = a0;
        for (ra, rb) in &cs[i..=j] {
            for l in &a[at..ra.start] {
                line(&mut out, ' ', l);
            }
            for l in &a[ra.clone()] {
                line(&mut out, '-', l);
            }
            for l in &b[rb.clone()] {
                line(&mut out, '+', l);
            }
            at = ra.end;
        }
        for l in &a[at..a1] {
            line(&mut out, ' ', l);
        }
        i = j + 1;
    }
    out
}

/// How many differences Myers's diff may find in a stretch between anchors
/// before the stretch is replaced whole: the time is at most the
/// stretch's length times this.
pub const MYERS_LIMIT: usize = 128;

/// How many times patience's anchoring is tried again inside a stretch
/// where Myers's diff gave up.
const PATIENCE_DEPTH: usize = 3;

/// The differences between two sequences: each a range of `a` replaced by
/// a range of `b`, in order, apart, none empty on both sides.
pub fn changes<T: Eq + Hash>(a: &[T], b: &[T]) -> Vec<(Range<usize>, Range<usize>)> {
    let mut out = Vec::new();
    stretch(a, b, 0..a.len(), 0..b.len(), 0, &mut out);
    // adjacent changes become one
    let mut merged: Vec<(Range<usize>, Range<usize>)> = Vec::with_capacity(out.len());
    for (ra, rb) in out {
        if ra.is_empty() && rb.is_empty() {
            continue;
        }
        match merged.last_mut() {
            Some((pa, pb)) if pa.end == ra.start && pb.end == rb.start => {
                pa.end = ra.end;
                pb.end = rb.end;
            }
            _ => merged.push((ra, rb)),
        }
    }
    merged
}

fn stretch<T: Eq + Hash>(
    a: &[T],
    b: &[T],
    mut ra: Range<usize>,
    mut rb: Range<usize>,
    depth: usize,
    out: &mut Vec<(Range<usize>, Range<usize>)>,
) {
    while ra.start < ra.end && rb.start < rb.end && a[ra.start] == b[rb.start] {
        ra.start += 1;
        rb.start += 1;
    }
    while ra.start < ra.end && rb.start < rb.end && a[ra.end - 1] == b[rb.end - 1] {
        ra.end -= 1;
        rb.end -= 1;
    }
    if ra.is_empty() || rb.is_empty() {
        out.push((ra, rb));
        return;
    }
    if let Some(found) = myers(a, b, ra.clone(), rb.clone()) {
        out.extend(found);
        return;
    }
    let anchors = if depth < PATIENCE_DEPTH {
        anchors(a, b, ra.clone(), rb.clone())
    } else {
        Vec::new()
    };
    if anchors.is_empty() {
        resync(a, b, ra, rb, out);
        return;
    }
    let (mut i, mut j) = (ra.start, rb.start);
    for (x, y) in anchors {
        stretch(a, b, i..x, j..y, depth + 1, out);
        i = x + 1;
        j = y + 1;
    }
    stretch(a, b, i..ra.end, j..rb.end, depth + 1, out);
}

/// How far [`resync`] looks ahead for the next common run, in tokens on
/// both sides together.
const RESYNC_WINDOW: usize = 256;

/// How far [`resync`] looks on one side for a long insertion or deletion,
/// in tokens (each such look costs at most this).
const RESYNC_REACH: usize = 1 << 16;

/// How many tokens in a row must agree for [`resync`] to take them as
/// common again.
const RESYNC_RUN: usize = 4;

/// Where neither Myers's diff nor anchors help (long stretches of repeated
/// tokens with many changes): walk both sides; at a difference, take the
/// nearest place ahead (within [`RESYNC_WINDOW`]) where [`RESYNC_RUN`]
/// tokens agree, else the nearest where one side's next tokens are found
/// on the other (within [`RESYNC_REACH`]), the tokens before it a change;
/// without one, the rest is one change. Not the smallest, but small, and
/// linear time but for the reach, which only long insertions use.
fn resync<T: Eq>(
    a: &[T],
    b: &[T],
    ra: Range<usize>,
    rb: Range<usize>,
    out: &mut Vec<(Range<usize>, Range<usize>)>,
) {
    let (mut i, mut j) = (ra.start, rb.start);
    let agree = |x: usize, y: usize| {
        (0..RESYNC_RUN).all(|k| {
            let (p, q) = (x + k, y + k);
            match (p < ra.end, q < rb.end) {
                (true, true) => a[p] == b[q],
                // (the ends agree with each other)
                (false, false) => true,
                _ => false,
            }
        })
    };
    while i < ra.end && j < rb.end {
        if a[i] == b[j] {
            i += 1;
            j += 1;
            continue;
        }
        // the nearest agreeing place, by the tokens skipped on both sides
        let mut found = None;
        'look: for k in 1..=RESYNC_WINDOW {
            for x in 0..=k {
                let y = k - x;
                if i + x <= ra.end && j + y <= rb.end && agree(i + x, j + y) {
                    found = Some((i + x, j + y));
                    break 'look;
                }
            }
        }
        // a long insertion or deletion: the next place where this side's
        // next tokens occur on the other, within a longer reach
        if found.is_none() {
            let reach = |n: usize| n.saturating_add(RESYNC_REACH);
            let ins = (j..rb.end.min(reach(j))).find(|&y| agree(i, y));
            let del = (i..ra.end.min(reach(i))).find(|&x| agree(x, j));
            found = match (ins, del) {
                (Some(y), Some(x)) if y - j <= x - i => Some((i, y)),
                (_, Some(x)) => Some((x, j)),
                (Some(y), None) => Some((i, y)),
                (None, None) => None,
            };
        }
        match found {
            Some((x, y)) => {
                out.push((i..x, j..y));
                i = x;
                j = y;
            }
            None => {
                out.push((i..ra.end, j..rb.end));
                return;
            }
        }
    }
    out.push((i..ra.end, j..rb.end));
}

/// The tokens that occur exactly once in each range, as pairs of places,
/// the longest run of them in the same order on both sides.
fn anchors<T: Eq + Hash>(
    a: &[T],
    b: &[T],
    ra: Range<usize>,
    rb: Range<usize>,
) -> Vec<(usize, usize)> {
    // per token: its count in a, its count in b, its place in a
    let mut seen: HashMap<&T, (u32, u32, usize)> = HashMap::new();
    for i in ra.clone() {
        let e = seen.entry(&a[i]).or_insert((0, 0, i));
        e.0 = e.0.saturating_add(1);
    }
    let mut pairs = Vec::new();
    for j in rb.clone() {
        if let Some(e) = seen.get_mut(&b[j]) {
            e.1 = e.1.saturating_add(1);
        }
    }
    for j in rb {
        if let Some(&(1, 1, i)) = seen.get(&b[j]) {
            pairs.push((i, j));
        }
    }
    // pairs are in b's order: the longest run increasing in a's
    pairs.sort_unstable_by_key(|p| p.1);
    longest_increasing(&pairs)
}

/// The longest subsequence of pairs increasing in their first place
/// (patience sorting, n log n).
fn longest_increasing(pairs: &[(usize, usize)]) -> Vec<(usize, usize)> {
    // tails[k]: the index in `pairs` of the least last element of a run of
    // k + 1; back[i]: the element before pairs[i] in its run
    let mut tails: Vec<usize> = Vec::new();
    let mut back: Vec<Option<usize>> = vec![None; pairs.len()];
    for (i, p) in pairs.iter().enumerate() {
        let k = tails.partition_point(|&t| pairs[t].0 < p.0);
        back[i] = k.checked_sub(1).map(|k| tails[k]);
        if k == tails.len() {
            tails.push(i);
        } else {
            tails[k] = i;
        }
    }
    let mut out = Vec::with_capacity(tails.len());
    let mut at = tails.last().copied();
    while let Some(i) = at {
        out.push(pairs[i]);
        at = back[i];
    }
    out.reverse();
    out
}

/// Myers's diff of the ranges, if it finds the smallest script within
/// [`MYERS_LIMIT`] differences: as replacements.
fn myers<T: Eq>(
    a: &[T],
    b: &[T],
    ra: Range<usize>,
    rb: Range<usize>,
) -> Option<Vec<(Range<usize>, Range<usize>)>> {
    let (n, m) = (ra.len() as isize, rb.len() as isize);
    let max = (MYERS_LIMIT as isize).min(n + m);
    let off = max + 1;
    let mut v = vec![0isize; (2 * max + 3) as usize];
    let mut trace: Vec<Vec<isize>> = Vec::new();
    let eq = |x: isize, y: isize| a[ra.start + x as usize] == b[rb.start + y as usize];
    let mut found = None;
    'outer: for d in 0..=max {
        trace.push(v.clone());
        let mut k = -d;
        while k <= d {
            let idx = (k + off) as usize;
            let mut x = if k == -d || k != d && v[idx - 1] < v[idx + 1] {
                v[idx + 1]
            } else {
                v[idx - 1] + 1
            };
            let mut y = x - k;
            while x < n && y < m && eq(x, y) {
                x += 1;
                y += 1;
            }
            v[idx] = x;
            if x >= n && y >= m {
                found = Some(d);
                break 'outer;
            }
            k += 2;
        }
    }
    let d_end = found?;
    // walk back: each step a deletion or an insertion, then a diagonal
    let (mut x, mut y) = (n, m);
    // the script backwards: (x, y) where a token of a (deleted) or b
    // (inserted) differs
    let mut del: Vec<isize> = Vec::new();
    let mut ins: Vec<isize> = Vec::new();
    for d in (1..=d_end).rev() {
        let v = &trace[d as usize];
        let k = x - y;
        let idx = (k + off) as usize;
        let down = k == -d || k != d && v[idx - 1] < v[idx + 1];
        let pk = if down { k + 1 } else { k - 1 };
        let px = v[(pk + off) as usize];
        let py = px - pk;
        if down {
            ins.push(py);
        } else {
            del.push(px);
        }
        x = px;
        y = py;
    }
    del.reverse();
    ins.reverse();
    // as replacements: runs of deletions and insertions at the same place
    let mut out: Vec<(Range<usize>, Range<usize>)> = Vec::new();
    let (mut di, mut ii) = (0, 0);
    let (mut x, mut y) = (0isize, 0isize);
    while di < del.len() || ii < ins.len() {
        // move along the diagonal to the next difference
        let nx = del.get(di).copied().unwrap_or(n);
        let ny = ins.get(ii).copied().unwrap_or(m);
        let step = (nx - x).min(ny - y);
        x += step;
        y += step;
        let (sx, sy) = (x, y);
        loop {
            if del.get(di) == Some(&x) {
                x += 1;
                di += 1;
            } else if ins.get(ii) == Some(&y) {
                y += 1;
                ii += 1;
            } else {
                break;
            }
        }
        out.push((
            ra.start + sx as usize..ra.start + x as usize,
            rb.start + sy as usize..rb.start + y as usize,
        ));
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(old: &str, new: &str) -> Vec<Edit> {
        let es = edits(old, new);
        assert_eq!(apply(old, &es), new, "{old:?} -> {new:?}: {es:?}");
        for w in es.windows(2) {
            assert!(w[0].range.end < w[1].range.start, "{es:?}");
        }
        es
    }

    #[test]
    fn word_by_word() {
        let es = check("a *b* c\n", "a _b_ c\n");
        assert_eq!(
            es,
            [
                Edit {
                    range: 2..3,
                    text: "_".into()
                },
                Edit {
                    range: 4..5,
                    text: "_".into()
                }
            ]
        );
        // a reflow changes the spaces and line endings only
        let es = check("one two\nthree four\n", "one\ntwo three\nfour\n");
        assert!(es.iter().all(|e| e.text.trim().is_empty()), "{es:?}");
        assert_eq!(es.len(), 3);
    }

    #[test]
    fn ends_and_empties() {
        check("", "x\n");
        check("x\n", "");
        check("same\n", "same\n");
        check("a\r\nb\r\n", "a\nb\n");
        check("é ü\n", "é  ü\n");
    }

    #[test]
    fn many_changes_stay_correct() {
        // more differences than Myers is allowed, with and without anchors
        let old: String = (0..2000).map(|i| format!("w{i} ")).collect();
        let new: String = (0..2000).map(|i| format!("w{i}\n")).collect();
        let es = check(&old, &new);
        assert_eq!(es.len(), 2000, "each space its own edit");
        let old = "a ".repeat(3000);
        let new = "b ".repeat(3000);
        check(&old, &new);
    }

    #[test]
    fn repeated_text_keeps_small_edits() {
        // no token is unique, and more changes than Myers may find: each
        // change still its own small edit
        let para = "a b c d e f g h i j k l m n o p\n\n";
        let old = para.repeat(200);
        let new = para
            .replace("c d", "c  d")
            .replace("\n\n", "\n\nx\n\n")
            .repeat(200);
        let es = check(&old, &new);
        assert!(es.len() <= 400 + 2, "{}", es.len());
        assert!(
            es.iter().all(|e| e.range.len() <= 2 && e.text.len() <= 4),
            "{es:?}"
        );
    }

    #[test]
    fn myers_is_smallest() {
        let a: Vec<char> = "ABCABBA".chars().collect();
        let b: Vec<char> = "CBABAC".chars().collect();
        let cs = changes(&a, &b);
        let cost: usize = cs.iter().map(|(x, y)| x.len() + y.len()).sum();
        assert_eq!(cost, 5);
    }

    #[test]
    fn unified() {
        let old = "a\nb\nc\nd\ne\nf\ng\nh\ni\nj\n";
        let new = "a\nB\nc\nd\ne\nf\ng\nh\ni\nJ";
        let d = unified_diff("x.md", "x.md", old, new);
        assert_eq!(
            d,
            "--- x.md\n+++ x.md\n@@ -1,5 +1,5 @@\n a\n-b\n+B\n c\n d\n e\n@@ -7,4 +7,4 @@\n g\n h\n i\n-j\n+J\n\\ No newline at end of file\n"
        );
        assert_eq!(unified_diff("a", "b", "x\n", "x\n"), "");
        assert_eq!(
            unified_diff("a", "b", "", "x\n"),
            "--- a\n+++ b\n@@ -0,0 +1 @@\n+x\n"
        );
    }
}
