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
  attributes and would be deleted.
- **The default `normalize` (no key) in pfm is `div-bare-text` alone**
  (and `table-widths` where pfm reads widths from a table's drawing,
  which is drawn again). The other normalizations drop what pandoc's
  writers cannot write back; pandadown's can, so nothing in a text is
  lost unless the profile asks for it: an empty comment, a code block's
  blank lines at its ends, a cell's line break stay. In the CommonMark
  flavours the default is all five, as panblack's.
- **pfm's tables keep their syntax** (decided 2026-12-15): every pfm
  profile (the recommended one and any a configuration makes) reads and
  writes with pandadown's `table_syntax` on, so the style's tables are a
  pipe table where one fits, unless written as a grid table: a grid
  table stays a grid table, formatted as one (an editor's table helpers
  write grid tables, and Format Document no longer rewrites them as pipe
  tables). The reader records each table's syntax as an attribute
  (`table-syntax=grid`), which the writer never writes; both readings of
  the guard carry it, so the same AST still decides. It is pandablack's
  own, not panblack's (pandoc has no such extension): the profile keeps
  its extensions as written (`reader`, `writer`), `Profile::reading` and
  `writing` add it, and naming `table_syntax` in `from` or `to` is an
  error (Invalid). So the command's cache key (the profile, and the
  executable's digest) changes only by the digest. The checks render
  what pandoc would, so the `html` check and the place of a rejection
  read and render without the attribute; only the guard's comparison of
  the ASTs has it. The CommonMark
  readings have no grid tables and no such extension.
- **pfm's labels are kept** (decided 2026-12-22): every pfm profile
  also has pandadown's `source_syntax` on, as `table_syntax` and by the
  same rules: the labels of notes, reference links and examples, where a
  note was defined, and an identifier typed are attributes in both
  readings of the guard, never written, not a name for `from` or `to`,
  and off in the checks' renders (`pandadown::remove_source_marks`).
- **Without `eol`, LF on every platform** (decided 2026-12-23): a file is
  formatted to the same bytes wherever the formatter runs, so a repository
  checked on Linux passes on Windows. panblack, by pandoc's default, writes
  the platform's. **`eol: native`** asks for the platform's, decided when
  the library is built (CRLF on Windows). The input's carriage returns are
  dropped either way. A checkout that converts to CRLF (git's
  `core.autocrlf`) needs `eol: crlf`, or `eol=lf` in `.gitattributes`.
- **Windows.** Reports name files with `\`, as ruff's and black's do there;
  `paths`, `excludes` and `profile_for` take `/`, on every platform. A
  `paths` entry or `defaults:` file that names a drive or a share is
  refused before the file system is asked (asking a share connects to its
  server). Hooks are started as programs: a `.cmd` or `.bat` needs its
  extension. The cache is under `%LOCALAPPDATA%` unless `XDG_CACHE_HOME`
  is set.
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

## A YAML metadata block

The AST keeps metadata's values, not how they were typed: comments,
anchors, tags, and that `5`, `2.0`, `yes` or `2026-01-02` was a number, a
boolean or a date (pandoc's metadata has text and booleans). So:

- The block at the top of a file is written again only where that changes
  its **layout** alone: both blocks, read as YAML, hold the same keys in
  the same order, the same values and types, and the old one has no
  comment, anchor, alias, tag or quoted date (`yaml.rs`: `same_but_layout`,
  by the scanner's events and spans, not by looking for `#`).
- Else it is **kept as typed, byte for byte**, from its `---` to its
  closing line (pandadown's `metadata_block` says how many lines), and
  the text under it is formatted. The guard reads the whole text, block
  included, as ever; formatting it again keeps it again.
- `Outcome::Formatted::metadata_kept` says so, and the command's `-v`.
- A pandoc title block (`%` lines) before the YAML block is written into
  one YAML block with it, comments and all lost; the guard's checks still
  hold.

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

## The command

`crates/pandablack-cli` builds `pandablack`, a drop-in for panblack's
command on the formats pandablack supports: the same options, reports,
summary line and exit codes (0 ok, 1 `--check` found changes, 2 rejected,
3 usage, config, IO or hook), so a script or a pre-commit hook that runs
panblack runs this. The library does the formatting; the command reads,
writes, discovers, caches and runs hooks. What differs, and why:

- **Which files.** As the guide says: git's list (`git ls-files -z
  --cached --others --exclude-standard`, a process with a fixed argument
  list), else a walk; the profile's `excludes` and extensions are the
  library's (`profile_for`), applied to every candidate, so what the
  command formats is what the library says a profile covers. Two
  additions for safety: git is run with `--no-optional-locks` and
  `core.fsmonitor=false` (a repository's own configuration must not start
  a program or write the index); and **a symbolic link found in a listing
  is not followed** (a repository could point one anywhere, and the
  command writes in place). A link named on the command line is taken if a
  profile covers it. panblack follows links.
- **No config.** `pandablack PATH...` and `pandablack -` use the library's
  recommended profile for `pfm-smart` (panblack's would be pandoc's
  `markdown`, which pandablack refuses) on the given paths below the
  working directory.
- **Reports.** panblack's wording, with "pandadown" for "pandoc" and the
  line of the first difference added to a rejection
  (`first difference near line N`). The `-v` note for a file accepted by
  the checks does not name them (the library reports only that it was).
  No "partly reformatted" (notebooks are not pandablack's).
- **`-` and a bad input.** A rejection writes the input back unchanged
  (exit 2); so does an input that is not UTF-8 (exit 3), as a pipe must
  never lose the document. `--stdin-filename` picks the profile by the
  library's `profile_for`; git's ignore list is not asked.
- **`defaults:`.** Read relative to the config file; an absolute path, a
  `..`, or a symbolic link out of the config's folder is an error.
- **Threads.** `-j` standard threads over a shared counter, results in
  path order; each thread has a 256 MiB stack (the parser recurses; the
  stack is address space, not memory used). A panic in the library is a
  `error:` for that file, not a crash.
- **Cache.** One file per key in `$XDG_CACHE_HOME/pandablack/` (else
  `~/.cache/pandablack/`): path (relative to the config's folder) and the
  SHA-256 of the content last accepted (the `sha2` crate, MIT or
  Apache-2.0). The key is the digest of: pandablack's and pandadown's
  versions, **the digest of the executable itself** (pandadown's version
  alone does not change when its writer does, and a stale entry would
  skip a file a new build would change; a new build starts a new cache),
  the config's folder, and the resolved profile (its `Debug` text: a
  `defaults:` file's contents are in it; its `paths` and number are not,
  as in panblack). Recording follows panblack's rules (accepted, no failed
  hook, hooks left the file as written; `--check` and `--diff` record only
  unchanged files without hooks; rejected and failed files are forgotten).
  Reading or writing it never fails a run; the file is replaced
  atomically; two runs at once may lose one's entries.
- **Hooks.** Argv lists, `{path}` replaced (everywhere in an argument),
  run in the config's folder with no standard input, after a file is
  accepted and written; not for rejected files, `--check`, `--diff` or
  `-`. A hook is a program the config names: do not run the command in a
  repository whose config you do not trust.

Tests: `crates/pandablack-cli/tests/cli.rs` runs the binary on temporary
folders, with and without a git repository.

## On real documents (2026-12-22)

974 real documents of the author's in pandoc's markdown, read in place
and never committed ("the private corpus"), the recommended profile
(`pfm-smart`, `check: [source, html]`):

| | pandadown's pfm 1.1 | pfm 1.2 |
|---|---|---|
| rejected or failed | 0 | 0 |
| changed by a second run | 0 | 0 |
| files changed, `wrap: preserve` | 891 | 870 |
| files changed, `wrap: none` | 898 | 882 |
| files changed, `wrap: auto` at 72 | 947 | 944 |
| lines of metadata changed | 2,316 | 866 |
| lines given a backslash | 984 | 31 |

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
Of 399 pairs (401 before pandadown's writer had its formatter's style,
which leaves one more file unchanged), the only
exceptions are `pandoc/raw_tex.md` in each of the six runs: a code block's trailing blank line, which the
`code-block-blank-lines` normalization drops, as stated. (Before carriage
returns were dropped, `regression.md` also differed: see the guard.)

Time against size (`cargo test --release --test corpus -- --ignored`;
the inputs joined, `gfm`, `wrap: auto`, so every paragraph is reflowed and
goes through the checks): 0.3 MB in 0.04 s (2,828 edits), 1.1 MB in
0.19 s, 4.2 MB in 0.75 s: linear.

A rejection seen: a note in a metadata field (`title: a^[note]` in pfm),
which pandadown's writer did not write back; both checks saw it, and the
line was the title's. Since then the writer writes it back, so the
tests take a note whose only content is an image (`a^[![b](c.png)]`),
which the writer wrote as a figure, then emphasis inside emphasis that
opens mid-word; it writes both back now, so the tests take an example list
in a footnote's definition, inside another list (on the closed list of what
pandadown's writer cannot write, entry 25): writing it again gives the same text, so only the HTML check
sees it.

## Linux

Two builds (RELEASING.md). The glibc one is built against glibc 2.28: an old
floor costs nothing at run time, a program using the system's glibc whatever
it was built against. The musl one is one static file for any Linux, and its
allocator is mimalloc: musl's own takes a lock that the threads of `-j` queue
on. Measured 2026-12-23, `--check` on 420 files: with musl's allocator about
6 times glibc's time on 8 threads and 26 times on 32. With mimalloc, on
another 420 files (3.2 MB, 32 CPUs):

| threads | glibc | musl with mimalloc |
|---|---|---|
| 1 | 351 ms | 355 ms |
| 8 | 73 ms | 74 ms |
| 32 | 69 ms | 71 ms |

mimalloc is the command's alone: a program using the library chooses its own
allocator.
