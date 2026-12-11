# Status

Last updated 2026-12-11. Why each thing is as it is: DESIGN.md.

## What works

| | state |
|---|---|
| configuration | `.panblack.yaml`: every key of panblack's guide, its defaults, unknown keys an error, `defaults:` through the caller's reader; refusals with panblack's pointer for what pandablack cannot honour |
| `profile_for` | paths, extensions, gitignore-style excludes; a path two profiles cover is an error |
| `format` | the guard (same AST, else every check; `source` and `html`), the five normalizations, `raw: native`, `attribute`, `auto`, `eol`, input read as pandoc's command reads it |
| edits | word by word, apart, applying them gives the formatted text; a unified diff for `--diff` |
| tests | 23 unit, 8 configuration, 10 format, 1 corpus (67 inputs × 4 flavours × 2 wraps: 0 rejected, all fixed points); `scripts/ci-local` |
| oracle | pandoc 3.14 on 401 accepted pairs: the same HTML but for one stated normalization (DESIGN.md) |

## Known limits

- `raw: auto` falls back to the attribute form for the whole file, not per
  element, when native raw content does not come back (pandadown's writer
  takes no per-element choice). Not reached on the test inputs.
- `markdown-headings`, `reference-links`, `reference-location`, `ascii`,
  `indented-code-classes` and `abbreviations` are refused unless they ask
  for what pandadown already does; added when the writer has them.
- The output is pandadown's writer's, whose style is being decided; the
  tests check fixed points and ASTs, not bytes.
- The place of a rejection is found by comparing top-level blocks' HTML:
  it may point to an earlier block when a difference only the guard sees
  (the AST, not the HTML) comes first.
- Not fuzzed yet.

## Next

- The command, `crates/pandablack-cli`: panblack's command line, reports,
  exit codes, cache and hooks.
- Fuzzing `format` (fixed points, edits, no panic) and a larger corpus.
