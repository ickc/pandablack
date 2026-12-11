"""pandoc as the oracle for pandablack's guarantee.

For every file of pandadown's test inputs that pandablack accepts in the
CommonMark family (commonmark, commonmark_x, gfm; the recommended profile,
with wrap: preserve and wrap: auto), pandoc must give the same HTML for the
original and the formatted text: rendered as panblack's checks render
(no wrapping; every metadata field, then the body).

    python3 -I scripts/oracle.py [--pandoc PANDOC] [--data DIR]

It runs `cargo test --release --test corpus` (CARGO_TARGET_DIR as set) to
write the formatted texts into a temporary folder, then pandoc on each pair.
Prints the counts and every exception; exits 1 if there is one.
"""

import argparse
import os
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent.parent

# the corpus test's flavours, and how pandoc reads them (the profile's
# reading)
READINGS = {
    "commonmark": "commonmark",
    "commonmark_x": "commonmark_x-smart",
    "gfm": "gfm-smart",
}


def render(pandoc, reading, template, path):
    r = subprocess.run(
        [pandoc, "-f", reading, "-t", "html", "--wrap=none", "--template", template, path],
        capture_output=True,
        text=True,
    )
    if r.returncode != 0:
        return None, r.stderr.strip()
    return r.stdout.strip(), None


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--pandoc", default="pandoc", help="pandoc 3.14")
    ap.add_argument("--data", default=str(HERE.parent / "pandadown" / "tests" / "data"))
    args = ap.parse_args()
    data = Path(args.data)
    with tempfile.TemporaryDirectory() as tmp:
        out = Path(tmp) / "out"
        out.mkdir()
        env = dict(os.environ, PANDABLACK_CORPUS_OUT=str(out))
        subprocess.run(
            ["cargo", "test", "--release", "-q", "--test", "corpus"],
            cwd=HERE,
            env=env,
            check=True,
            stdout=subprocess.DEVNULL,
        )
        template = Path(tmp) / "check.html"
        template.write_text("$meta-json$\n$body$\n")
        exceptions = []
        total = 0
        for run in sorted(out.iterdir()):
            flavour, _, wrap = run.name.rpartition("-")
            if flavour not in READINGS:
                continue
            reading = READINGS[flavour]
            same = 0
            for formatted in sorted(run.iterdir()):
                original = data / formatted.name.replace("__", "/")
                total += 1
                a, ea = render(args.pandoc, reading, str(template), str(original))
                b, eb = render(args.pandoc, reading, str(template), str(formatted))
                if ea or eb:
                    exceptions.append(f"{run.name} {original.relative_to(data)}: pandoc failed: {ea or eb}")
                elif a != b:
                    exceptions.append(f"{run.name} {original.relative_to(data)}: the HTML differs")
                else:
                    same += 1
            print(f"{flavour}, wrap: {wrap}: {same} of {len(list(run.iterdir()))} accepted files give pandoc the same HTML")
        for e in exceptions:
            print("  exception:", e)
        print(f"{total} pairs, {len(exceptions)} exceptions")
        return 1 if exceptions else 0


if __name__ == "__main__":
    sys.exit(main())
