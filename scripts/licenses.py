#!/usr/bin/env python3
"""Writes android/app/src/main/assets/licenses/third-party.txt (and agpl-3.0.txt, a copy of LICENSE): every library and font that ships in the APK, with its licence.

Rust: the crates linked into libsidenav_bridge.so, with the licence files from each crate's source (grouped when the
text is identical). Java/Kotlin: the release runtime classpath from Gradle, mapped to a licence by group; an unknown
group stops the script, so a new dependency gets a licence check instead of a guess.

Run after changing dependencies: python3 scripts/licenses.py
"""
import json
import re
import subprocess
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
OUT = REPO / "android/app/src/main/assets/licenses/third-party.txt"

# Java/Kotlin licences by Maven group (prefix) or group:artifact; checked against the POMs when added
JAVA = [
    ("org.maplibre.gl:android-sdk-geojson", "Apache-2.0"),
    ("org.maplibre.gl:android-sdk-turf", "Apache-2.0"),
    ("org.maplibre.gl:", "MapLibre (BSD-2-Clause)"),
    ("androidx.", "Apache-2.0"),
    ("org.jetbrains", "Apache-2.0"),
    ("com.google.code.gson", "Apache-2.0"),
    ("com.google.guava", "Apache-2.0"),
    ("com.jakewharton.timber", "Apache-2.0"),
    ("com.squareup.", "Apache-2.0"),
    ("org.jspecify", "Apache-2.0"),
]
LICENCE_FILE = re.compile(r"^(LICEN[CS]E|COPYING|COPYRIGHT|NOTICE|UNLICENSE)", re.I)


def run(cmd, cwd):
    return subprocess.run(cmd, cwd=cwd, check=True, capture_output=True, text=True).stdout


def rust():
    bridge = REPO / "bridge"
    tree = run(["cargo", "tree", "-e", "normal", "--target", "aarch64-linux-android", "--prefix", "none",
                "--format", "{p}", "--offline"], bridge)
    shipped = set()
    for line in tree.splitlines():
        m = re.match(r"(\S+) v(\S+)", line)
        if m and not m.group(1).startswith("sidenav-"):
            shipped.add((m.group(1), m.group(2)))
    meta = json.loads(run(["cargo", "metadata", "--format-version", "1", "--offline",
                           "--filter-platform", "aarch64-linux-android"], bridge))
    by_text = {}  # licence text -> [crate names]
    for p in meta["packages"]:
        if (p["name"], p["version"]) not in shipped:
            continue
        shipped.discard((p["name"], p["version"]))
        d = Path(p["manifest_path"]).parent
        files = sorted(f for f in d.iterdir() if f.is_file() and LICENCE_FILE.match(f.name))
        # dual-licensed: use the MIT option (short, carries the copyright) and skip the repeated Apache text
        mit = [f for f in files if "MIT" in f.name.upper() or re.match(r"(?i)^(COPYRIGHT|NOTICE)", f.name)]
        if "MIT" in (p.get("license") or "") and any("MIT" in f.name.upper() for f in mit):
            files = mit
        if files:
            text = "\n\n".join(f.read_text(errors="replace").strip() for f in files)
        elif "Apache-2.0" in (p.get("license") or ""):
            text = "No licence file in the crate; used under Apache-2.0 (text at the end)."
        else:
            sys.exit(f"no licence file in {p['name']} {p['version']} ({d})")
        by_text.setdefault(text, []).append(f"{p['name']} {p['version']} ({p.get('license')})")
    if shipped:
        sys.exit(f"crates without metadata: {sorted(shipped)}")
    parts = []
    for text, crates in sorted(by_text.items(), key=lambda kv: sorted(kv[1])[0]):
        parts.append("\n".join(sorted(crates)) + "\n\n" + text)
    return parts


def java():
    out = run(["./gradlew", "-q", ":app:dependencies", "--configuration", "releaseRuntimeClasspath"], REPO / "android")
    coords = {}
    for m in re.finditer(r"([\w.\-]+):([\w.\-]+)(?::([\w.\-]+))?(?: -> ([\w.\-]+))?", out):
        group, artifact, version, resolved = m.groups()
        if "." not in group:
            continue
        coords[f"{group}:{artifact}"] = resolved or version or "?"
    by_lic = {}
    for ga, v in sorted(coords.items()):
        lic = next((l for prefix, l in JAVA if ga.startswith(prefix)), None)
        if lic is None:
            sys.exit(f"unknown licence for {ga}: check its POM and add it to JAVA in {__file__}")
        by_lic.setdefault(lic, []).append(f"{ga} {v}")
    return by_lic


def main():
    rust_parts = rust()
    java_parts = java()
    sep = "\n\n" + "=" * 60 + "\n\n"
    lines = ["SideNav enthält die folgenden Bibliotheken und Schriften. Ihre Lizenzen gelten für den jeweiligen Teil.",
             "The texts of Apache-2.0 and the MapLibre licences follow at the end."]
    doc = "\n".join(lines) + sep
    doc += "JAVA / KOTLIN LIBRARIES" + sep
    doc += sep.join(f"{lic}:\n\n" + "\n".join(items) for lic, items in sorted(java_parts.items()))
    doc += sep + "RUST CRATES (libsidenav_bridge.so)" + sep + sep.join(rust_parts)
    lic_dir = REPO / "scripts/licenses"  # texts not found in the dependencies themselves
    doc += sep + "MAPLIBRE NATIVE" + sep + (lic_dir / "maplibre-LICENSE.md").read_text().strip()
    doc += sep + "MAPLIBRE NATIVE: THIRD-PARTY CODE" + sep + (lic_dir / "maplibre-LICENSES.core.md").read_text().strip()
    doc += sep + "FONT: BARLOW (map labels, as glyphs in assets/map/fonts)" + sep + (lic_dir / "barlow-OFL.txt").read_text().strip()
    doc += sep + "APACHE LICENSE 2.0" + sep + (lic_dir / "apache-2.0.txt").read_text().strip() + "\n"
    OUT.write_text(doc)
    # the app ships SideNav's own licence too (AGPL: recipients get a copy of it)
    (OUT.parent / "agpl-3.0.txt").write_text((REPO / "LICENSE").read_text())
    print(f"{OUT.relative_to(REPO)}: {len(doc) // 1024} KiB, {sum(len(v) for v in java_parts.values())} Java/Kotlin "
          f"libraries, {len(rust_parts)} Rust licence groups")


if __name__ == "__main__":
    main()
