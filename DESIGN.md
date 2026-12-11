# Design

pandablack formats Markdown as [panblack](https://github.com/ickc/panblack)
does, with [pandadown](https://github.com/ickc/pandadown) as the reader and
writer instead of pandoc. This file says what the library does, why, and
what was decided; panblack's own guide (`docs/guide/`) and design notes
(`docs/developer/design.md`) are the specification it follows.

## The library

`crates/pandablack` has no input or output of its own, no threads and no
clock: the caller reads files and writes back what it is given. A command
line tool (to come: `crates/pandablack-cli`) and an editor call the same
functions, so one profile gives the same bytes in both.

- `Config::parse(text, name, read)`: `.panblack.yaml` into profiles.
  `read` gives a `defaults:` file's text (the library opens no file).
- `Config::profile_for(path)`: the profile that covers a path relative to
  the configuration's folder.
- `format(text, &profile)`: `Unchanged`, `Formatted { text, edits,
  by_checks }` or `Rejected { failed checks with their renders, line }`.
- `edits`, `apply`, `unified_diff`: the changes, for an editor and for
  `--diff`.
- `Profile::recommended(from)`, `STARTER_CONFIG`: a profile without a
  configuration, and what `init` prints (a pfm profile).

## The configuration

Every key of panblack's guide is read (`paths`, `exts`, `excludes`,
`check`, `normalize`, `raw`, `defaults`, `pandoc`, `ipynb`, `hooks`), with
panblack's defaults; an unknown key anywhere is an error, and so is a
`pandoc:` option outside panblack's list. YAML is read with
`saphyr-parser`'s events (YAML 1.2's core schema, as pandoc reads it since
3.13: `yes` is a string; a duplicate key is an error; aliases are copied up
to 100,000 nodes).

Errors are of two kinds (`ErrorKind`):

- **Invalid**: panblack would not take it either (unknown key, wrong type,
  unknown normalization...). `NAME: profile N: message`.
- **Refused**: panblack takes it, pandablack cannot honour it. The message
  names the profile and its paths, the key and why, then sends the person
  to panblack:

  ```
  .panblack.yaml, profile 2 (paths: [posts]): from: markdown is pandoc's markdown, which only pandoc reads.
    Format these files with panblack (https://github.com/ickc/panblack), which runs pandoc.
    pandablack formats commonmark, commonmark_x, gfm and pfm.
  ```

  (The command prefixes `pandablack: `.) The whole configuration is
  checked when it is read: one refused profile refuses the configuration.

What is refused: a reading other than `commonmark`, `commonmark_x`, `gfm`
and `pfm` (a profile without `from` reads pandoc's default, `markdown`);
an extension pandadown does not know, and `sourcepos`; notebooks (`ipynb:`,
`.ipynb` in `exts` or `paths`); a check other than `source` and `html`
(`html5` is taken as `html`); `raw: pandoc`; `markdown-headings`,
`reference-links`, `reference-location` and `ascii` with any value but the
one pandadown's writer does anyway (`atx`, `false`, `document`, `false`:
those are taken); `indented-code-classes` but an empty list;
`abbreviations`.

Decisions:

- **pfm's refusals do not name panblack**, which reads no pfm: they end
  with what pandablack formats only.
- **`normalize: [table-widths]` under pfm's `table_width_attributes`** (on
  by default in pfm) is refused: the widths are stated in the caption's
  attributes and would be deleted. **The default `normalize` (no key)
  leaves it out** there, so the recommended pfm profile works unchanged.
- **`eol: native`** is decided when the library is built (CRLF on
  Windows), as pandoc's is the platform's.
- `to` must be `from`'s format; only its extensions may differ (panblack's
  rule). `reader` and `writer` are pandoc's other names for them.

`profile_for` follows panblack's discovery without the file system: a
path equal to an entry of `paths` is covered whatever its extension;
otherwise a path below an entry, with an extension of `exts`, nothing on
the way excluded. Excludes are gitignore-style globs (a trailing `/`:
folders only; another `/`: anchored at the configuration's folder; else a
name at any depth; wildcards match a leading dot; `*`, `?`, `[...]`,
`**/`). A path covered by two profiles is an error (`Overlap`). Which
files a folder holds (git's list) is the command's.

## The guard

As panblack's design notes give it:

```
A  = normalize(parse(x))
x' = write(A)
A' = normalize(parse(x'))
A == A'                                  -> accept (no check rendered)
every check renders A and A' alike       -> accept (by the checks)
else                                     -> reject
```

- The input is read as pandoc's command reads it: a byte order mark and
  **every** carriage return dropped (a lone CR is no line ending to
  pandoc's command, though it is to CommonMark's reader: found by the
  oracle on pandadown's `regression.md`), tabs expanded to `tab-stop`.
- `x' == x` (after `eol`) is `Unchanged`, without a second read.
- `source` compares `write(A)` with `write(A')`. `html` compares
  pandadown's HTML (pandoc's, on all of pandadown's tests) of every
  metadata field and the body, **without wrapping** (soft breaks as
  spaces), as panblack's checks render; surrounding white space stripped.
- **The place of a rejection**: the first top-level block whose HTML
  differs, as a line of the original (`markdown_to_html_blocks` gives each
  block's lines), with what the normalizations change (column widths,
  empty comments) left out of that comparison; if no block differs (the
  metadata does, or only a second run), the first line the formatting
  changed. pandadown has no public map from AST blocks to lines, so the
  blocks are compared as HTML; this is a pointer for the person, not part
  of the decision.

## Normalizations

The five of panblack, as passes over panir's AST applied after every
read (on the blocks and the metadata), exactly as panblack's
`Panblack.Normalize` defines them: `table-widths` (every column width the
default), `table-cell-breaks` (soft breaks in cells, not captions, become
spaces), `code-block-blank-lines` (a code block's leading and trailing
blank lines dropped), `div-bare-text` (a `Plain` directly in a `Div`
becomes a `Para`), `empty-comments` (raw HTML blocks that are only
`<!-- -->` dropped, at any depth).

## Raw content

pandadown's writer already decides per element: raw HTML and TeX are
written natively where that reads back alone as the same element, else in
the attribute form; `latex` (which native TeX reads as `tex`) and formats
without a native syntax (`typst`) always in the attribute form. That is
panblack's `native`. So, without changing pandadown:

- `native`: the writer as it is.
- `attribute`: the writer without `raw_html` and `raw_tex`, so every raw
  element goes in the attribute form.
- `auto`: `native`; if the raw elements read back from it are not the
  original's (a context the writer's own check alone cannot see), **the
  whole file in the attribute form**. panblack switches only the elements
  that did not come back, over rounds; doing that here needs the writer to
  take a per-element choice, which pandadown does not offer. In practice
  the fallback is not reached: on pandadown's test inputs, `auto` and
  `native` write the same.
- `pandoc` is refused.

`raw` has no effect where the reading has no `raw_attribute` (`gfm`,
`commonmark`), as in panblack.

## Edits and the diff

`edits(old, new)`: the changes as byte ranges of the original and their
replacements, whole tokens each (a word, a run of spaces, a line ending,
one punctuation character), in order and apart; `apply` makes the new text
from them (tested on every formatted file). The words (all but white
space) are aligned first and then what lies between aligned words, so a
reflowed paragraph's edits are only its spaces and line endings and every
word keeps its place (an editor's cursor stays on its word).

The sequence diff (written here: no diff crate is needed): common start
and end trimmed; Myers's diff, the smallest, while it finds at most 128
differences; else patience's anchors (tokens once on each side, the
longest run in order), and the same again between anchors (three levels);
else a bounded greedy resync (the nearest place within 256 tokens where 4
tokens agree, else where one side's next tokens are found on the other
within 65,536). So the time is about linear whatever the texts, and the
changes are the smallest wherever a few tokens changed between kept ones.

`unified_diff` is `diff -u`'s format (three lines of context, `\ No
newline at end of file`), line by line with the same diff.

## Numbers (2026-12-11)

pandadown's 67 test inputs (`tests/data/**/*.md`), the recommended profile
(`check: [source, html]`, `columns: 72`, `smart` off where the flavour has
it), all normalizations, `raw: native`:

| flavour | wrap | unchanged | formatted, same AST | formatted by the checks | rejected |
|---|---|---|---|---|---|
| commonmark | preserve | 1 | 66 | 0 | 0 |
| commonmark | auto | 0 | 4 | 63 | 0 |
| commonmark_x | preserve | 0 | 67 | 0 | 0 |
| commonmark_x | auto | 0 | 2 | 65 | 0 |
| gfm | preserve | 0 | 67 | 0 | 0 |
| gfm | auto | 0 | 2 | 65 | 0 |
| pfm | preserve | 0 | 67 | 0 | 0 |
| pfm | auto | 0 | 4 | 63 | 0 |

Every formatted text is a fixed point (formatting it again is
`Unchanged`), and its edits give it exactly.

The oracle (`scripts/oracle.py`): pandoc 3.14 on the original and the
formatted text of every accepted file in the CommonMark family (rendered
as the `html` check renders: `--wrap=none`, the metadata and the body).
Of 401 pairs, the only exceptions are `pandoc/raw_tex.md` in each of the
six runs: a code block's trailing blank line, which the
`code-block-blank-lines` normalization drops, as stated. (Before carriage
returns were dropped, `regression.md` also differed: see the guard.)

Time against size (`cargo test --release --test corpus -- --ignored`;
the inputs joined, `gfm`, `wrap: auto`, so every paragraph is reflowed and
goes through the checks): 0.3 MB in 0.04 s (2,828 edits), 1.1 MB in
0.19 s, 4.2 MB in 0.75 s: linear.

A rejection seen: a note in a metadata field (`title: a^[note]` in pfm),
which pandadown's writer does not write back (a limit it records); both
checks see it, and the line is the title's.
