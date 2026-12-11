#!/usr/bin/env python3
"""Prints the CHANGELOG.md section of a version, for the GitHub release page.

Usage: python3 scripts/release-notes.py v0.2
Stops with an error when CHANGELOG.md has no "## [0.2]" section: move the Unreleased entries there before tagging.
"""
import re
import sys
from pathlib import Path

version = sys.argv[1].removeprefix("v")
text = (Path(__file__).resolve().parent.parent / "CHANGELOG.md").read_text()
m = re.search(rf"^## \[{re.escape(version)}\][^\n]*\n(.*?)(?=^## \[|^\[[^\]]+\]: |\Z)", text, re.S | re.M)
if not m or not m.group(1).strip():
    sys.exit(f"CHANGELOG.md has no entries for [{version}]")
# GitHub shows every line break in release notes: join the wrapped lines of an entry or paragraph
print(re.sub(r"\n[ \t]*(?=[^\s\-#])", " ", m.group(1).strip()))
