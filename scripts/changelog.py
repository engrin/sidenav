#!/usr/bin/env python3
"""Prints the release notes (Markdown) for a tag: the Conventional Commits since the previous tag, grouped.

Usage: python3 scripts/changelog.py v0.2 [owner/repo]
Needs the full history and the tags (actions/checkout with fetch-depth: 0).
"""
import re
import subprocess
import sys

GROUPS = [  # (prefixes, heading), in this order; commits without a known prefix go under "Sonstiges"
    (("feat",), "Neue Funktionen"),
    (("fix",), "Fehlerbehebungen"),
    (("perf",), "Performance"),
    (("refactor",), "Umbau"),
    (("docs",), "Dokumentation"),
    (("test",), "Tests"),
    (("ci", "build"), "Build und CI"),
    (("chore", "style"), "Wartung"),
]
OTHER = "Sonstiges"
COMMIT = re.compile(r"^(\w+)(?:\([^)]*\))?(!)?:\s*(.+)$")


def git(*args):
    return subprocess.run(["git", *args], check=True, capture_output=True, text=True).stdout.strip()


def main():
    tag = sys.argv[1]
    repo = sys.argv[2] if len(sys.argv) > 2 else None
    try:
        prev = git("describe", "--tags", "--abbrev=0", f"{tag}^")
    except subprocess.CalledProcessError:
        prev = None  # first release: everything up to the tag
    log = git("log", "--no-merges", "--format=%h %s", f"{prev}..{tag}" if prev else tag)

    groups = {h: [] for _, h in GROUPS} | {OTHER: []}
    for line in log.splitlines():
        sha, subject = line.split(" ", 1)
        m = COMMIT.match(subject)
        kind, text = (m.group(1).lower(), m.group(3)) if m else (None, subject)
        heading = next((h for kinds, h in GROUPS if kind in kinds), OTHER)
        if m and m.group(2):
            text += " **(inkompatibel)**"
        groups[heading].append(f"- {text[:1].upper()}{text[1:]} ({sha})")

    out = []
    for heading, items in groups.items():
        if not items:
            continue
        out.append(f"### {heading}\n\n" + "\n".join(items))
    if repo:
        url = f"https://github.com/{repo}/compare/{prev}...{tag}" if prev else f"https://github.com/{repo}/commits/{tag}"
        out.append(f"**Alle Änderungen**: {url}")
    print("\n\n".join(out) if out else "Keine Änderungen.")


if __name__ == "__main__":
    main()
