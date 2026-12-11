#!/usr/bin/env python3
"""Builds the public page (GitHub Pages): one index.html about the app with download links, plus the map catalogs
the app reads (maps/snr<N>.json, one per .snr format) and the shared map corrections (corrections.toml, listed on
the page; the app loads it under Menü → Korrekturen).

Usage: python3 scripts/site.py --catalogs DIR --app app.json --repo owner/name --out _site
  DIR holds snr<N>.json (catalog.json of release maps-snr<N>); app.json is `gh release view --json
  tagName,publishedAt,assets` of the latest app release, or {} when there is none.
"""
import argparse
import html
import json
import shutil
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
KIND = {"snr": "Routing", "idx": "Search", "pmtiles": "Map"}
FIX = {"stop": "Stop sign", "give_way": "Give way", "signals": "Traffic lights", "none": "No sign",
       "delay": "Extra delay", "avoid": "Road avoided"}
COMPASS = ["north", "north-east", "east", "south-east", "south", "south-west", "west", "north-west"]


def mb(n):
    return f"{n / 1e6:.0f} MB" if n >= 1e6 else f"{n / 1e3:.0f} kB"


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--catalogs", required=True)
    ap.add_argument("--app", required=True)
    ap.add_argument("--repo", required=True)
    ap.add_argument("--out", required=True)
    a = ap.parse_args()

    out = Path(a.out)
    shutil.rmtree(out, ignore_errors=True)
    (out / "maps").mkdir(parents=True)
    catalogs = {}
    for p in sorted(Path(a.catalogs).glob("snr*.json")):
        shutil.copy(p, out / "maps" / p.name)
        catalogs[int(p.stem[3:])] = json.loads(p.read_text())
    current = catalogs[max(catalogs)] if catalogs else {"regions": []}

    app = json.loads(Path(a.app).read_text() or "{}")
    apk = next((x for x in app.get("assets", []) if x["name"].endswith(".apk")), None)
    e = html.escape
    repo_url = f"https://github.com/{a.repo}"

    if apk:
        app_html = (f'<a class="button" href="{e(apk["url"])}">Download {e(apk["name"])}</a>'
                    f'<p class="muted">{e(app["tagName"])} · {mb(apk["size"])} · {e(app["publishedAt"][:10])} · '
                    f'<a href="{repo_url}/releases">all releases and changelog</a></p>')
    else:
        app_html = '<p class="muted">No release yet.</p>'

    rows = []
    for r in current["regions"]:
        files = " · ".join(f'<a href="{e(f["url"])}">{KIND.get(f["kind"], f["kind"])}</a> {mb(f["size"])}'
                           for f in r["files"])
        total = mb(sum(f["size"] for f in r["files"]))
        rows.append(f'<tr><td><strong>{e(r["name"])}</strong><br><span class="muted">OSM data of {e(r["date"])}'
                    f'</span></td><td>{files}</td><td>{total}</td></tr>')
    maps_html = ("<table><tr><th>Region</th><th>Files</th><th>Total</th></tr>" + "".join(rows) + "</table>"
                 if rows else '<p class="muted">No maps built yet.</p>')

    corr = tomllib.loads((ROOT / "site" / "corrections.toml").read_text()).get("correction", [])
    rows = []
    for c in corr:
        lat, lon = c["at"]
        where = (f'<a href="https://www.openstreetmap.org/?mlat={lat}&amp;mlon={lon}#map=19/{lat}/{lon}">'
                 f'{lat:.5f}, {lon:.5f}</a>')
        what = FIX.get(c["kind"], c["kind"]) + (f' ({c["seconds"]:g} s)' if "seconds" in c else "")
        h = c.get("heading")
        way = f"driving {COMPASS[round(h / 45) % 8]}" if h is not None else "both directions"
        rows.append(f'<tr><td><strong>{e(what)}</strong><br><span class="muted">{way}</span></td><td>{where}</td>'
                    f'<td>{e(c.get("note", ""))}</td></tr>')
    corr_html = ('<p><a class="button" href="corrections.toml">Download corrections.toml</a></p>'
                 + ("<table><tr><th>Correction</th><th>Where</th><th>Note</th></tr>" + "".join(rows) + "</table>"
                    if rows else '<p class="muted">No corrections yet.</p>'))

    page = (ROOT / "site" / "index.html").read_text()
    for key, value in {"{{APP}}": app_html, "{{MAPS}}": maps_html, "{{CORRECTIONS}}": corr_html,
                       "{{REPO}}": repo_url}.items():
        page = page.replace(key, value)
    (out / "index.html").write_text(page)
    for f in (ROOT / "site").iterdir():  # the other files of the page (icon)
        if f.name != "index.html":
            shutil.copy(f, out / f.name)
    print(f"{out}/index.html: app {app.get('tagName', '-')}, {len(current['regions'])} region(s), "
          f"catalogs {sorted(catalogs)}, {len(corr)} correction(s)")


if __name__ == "__main__":
    main()
