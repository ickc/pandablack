#!/usr/bin/env python3
"""What the release workflow checks first: the workspace's version is the one
pandablack-cli asks of pandablack and the one in Cargo.lock, has an entry in
CHANGELOG.md, and, for a tag, is the tag's.

    python3 scripts/release_check.py [--tag vVERSION] [--notes FILE]

Prints `version=`, `panir=` and `pandadown=` (the versions required of them)
and `prerelease=` lines, as GITHUB_OUTPUT takes them; --notes writes the
CHANGELOG's entry for the version to FILE.
"""

import argparse
import re
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def fail(message):
    sys.exit(f"release_check: {message}")


def toml(name):
    return tomllib.loads((ROOT / name).read_text(encoding="utf-8"))


def notes(version):
    """The lines under `## VERSION (date)`, to the next `## `."""
    text = (ROOT / "CHANGELOG.md").read_text(encoding="utf-8")
    heading = rf"^## {re.escape(version)}(?: [^\n]*)?\n"
    entry = re.search(heading + r"(.*?)(?=^## |\Z)", text, re.M | re.S)
    if not entry or not entry[1].strip():
        fail(f"CHANGELOG.md has no entry `## {version}`")
    return entry[1].strip() + "\n"


def main():
    args = argparse.ArgumentParser()
    args.add_argument("--tag")
    args.add_argument("--notes")
    args = args.parse_args()

    workspace = toml("Cargo.toml")["workspace"]
    version = workspace["package"]["version"]
    library = toml("crates/pandablack-cli/Cargo.toml")["dependencies"]["pandablack"]
    if library.get("version") != version:
        fail(f"the workspace is {version}, pandablack-cli asks for pandablack {library.get('version')}")
    lock = toml("Cargo.lock")["package"]
    for name in ("pandablack", "pandablack-cli"):
        locked = [p["version"] for p in lock if p["name"] == name]
        if locked != [version]:
            fail(f"{name} is {version} in Cargo.toml, {locked} in Cargo.lock")
    required = {}
    for name in ("panir", "pandadown"):
        required[name] = workspace["dependencies"][name].get("version")
        if not required[name]:
            fail(f"the {name} dependency names no version: crates.io needs one")
    if args.tag is not None and args.tag != f"v{version}":
        fail(f"tag {args.tag}, but the packages are {version}")
    entry = notes(version)
    if args.notes:
        Path(args.notes).write_text(entry, encoding="utf-8")
    print(f"version={version}")
    for name, v in required.items():
        print(f"{name}={v}")
    print(f"prerelease={'true' if '-' in version else 'false'}")


if __name__ == "__main__":
    main()
