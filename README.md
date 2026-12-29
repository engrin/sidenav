# SideNav

An offline navigation app for Android, built as a lightweight OsmAnd replacement. What sets it apart:
**routing respects which side of the street the destination is on.** You can tell SideNav, for example, that you
want the destination on your right when you arrive (useful in Germany, where that avoids crossing oncoming
traffic). The route is planned so you approach from the matching direction, and the final instruction says so:
"Ihr Ziel befindet sich rechts" / "Your destination is on the right".

> Status: early development. The router core works and is tested on Bremen and Oberbayern data. Offline address
> search (tachyon) works on the command line. The Android app has search, route overview, offline map, map downloads,
> your own corrections, and turn-by-turn guidance with German voice announcements (new, first drives pending); lane
> advice is next.

## Components

| Path | What it is | Status |
|---|---|---|
| `router/` | Own offline car router in Rust. One compact, read-only, memory-mapped file per region (`.snr`), in the style of [tachyon](https://github.com/marselnenaj/tachyon). Target side is part of the core search. | working (Bremen, Oberbayern) |
| `search/` | Offline address search: a thin Rust layer over [tachyon](https://github.com/marselnenaj/tachyon) (MIT). One memory-mapped `.idx` file per region. Returns the point and the street to give the router. | working (CLI) |
| `android/` | The SideNav app (Kotlin, MapLibre map, package `net.sidenav.app`). Calls the router and search through JNI (`bridge/`). | used on a phone: search, route overview, corrections; turn-by-turn and voice new |
| `data/` | OSM extracts and built data files. Not committed. | local only |
| `scripts/` | Setup and helper scripts. | |

## Setting up the development container

Base image: **Ubuntu 24.04 (x86_64)**. You need:

| Tool | Version | Why |
|---|---|---|
| Rust (rustup, cargo) | 1.75+ (stable is fine) | router, tachyon |
| Rust Android targets | `aarch64-linux-android`, `x86_64-linux-android`, `armv7-linux-androideabi` | building the native libraries for the app |
| `cargo-ndk` | latest | cross-compiling Rust with the Android NDK |
| JDK | 21 | Gradle / Android build, Planetiler (map tiles) |
| Android SDK command-line tools | latest | `sdkmanager` |
| Android SDK packages | `platform-tools`, `platforms;android-37.2`, `build-tools;36.1.0`, `ndk;30.0.16248370` | building the APK |
| clang, build-essential, pkg-config | distro | native builds |
| git, curl, unzip, zstd, ripgrep, python3 | distro | downloads, tachyon dumps (`.zst`), tooling |

Disk: plan for roughly 15 GB (SDK + NDK ~6 GB, Germany OSM extract ~4.5 GB, built data files).
Building the Germany data file needs a lot of RAM; 32 GB or more is comfortable.

Everything above is installed by one script (run as root, re-runnable):

```sh
./scripts/setup-container.sh
```

Then add the environment variables it prints to your shell profile:

```sh
export ANDROID_HOME=/opt/android-sdk
export ANDROID_NDK_HOME=$ANDROID_HOME/ndk/27.2.12479018
export PATH=$PATH:$ANDROID_HOME/cmdline-tools/latest/bin:$ANDROID_HOME/platform-tools
```

## Getting map data

**For the app:** the app downloads ready-built regions itself (Karten screen). They are rebuilt daily, when Geofabrik has a new extract, by the
`Maps` workflow and listed on the public page, https://engrin.github.io/sidenav/, together with the latest APK.
The page and the map list the app reads (`maps/snr<N>.json`) are published by the `Site` workflow.
Maps are published per `.snr` format on the release `maps-snr<N>` (N = `VERSION` in `router/src/format.rs`); an app
downloads only maps of its own format. Format 7 (SideNav 0.16) adds signposts: motorway exit numbers and junction
names (`highway=motorway_junction` `ref`/`name`) and the destinations of ramps and motorways (`destination`,
`destination:ref`, `destination:symbol`, `destination:lanes`, `destination:ref:lanes`, `junction:ref`). The app still
reads format-6 maps (without signposts) until the format-7 ones are downloaded.
The extract comes from Geofabrik. Geofabrik sometimes refuses GitHub's runners for hours: the workflow then keeps
trying for 45 minutes and falls back to the same region from [geo2day.com](https://geo2day.com/) (daily extracts
from BBBike's planet-daily, ODbL), unless that data is older than the published map (`scripts/osm-extract.sh`).
Each download is checked (MD5, `osmium fileinfo -e`); the map's date ("Stand") is the date of its OSM data, read
from the file (Geofabrik's replication timestamp, else the newest object), and `catalog.json` and the release notes
name the source.

**For development:** extracts come from Geofabrik. Use a small region for development and the full country for real use:

```sh
mkdir -p data
curl -L -o data/bremen-latest.osm.pbf  https://download.geofabrik.de/europe/germany/bremen-latest.osm.pbf   # ~20 MB, for testing
curl -L -o data/germany-latest.osm.pbf https://download.geofabrik.de/europe/germany-latest.osm.pbf          # ~4.5 GB
```

## Router usage

```sh
cd router
cargo build --release

# Build the routing file from an OSM extract
./target/release/sidenav-router build --pbf ../data/bremen-latest.osm.pbf --out ../data/bremen.snr

# Route with the destination on the right-hand side
./target/release/sidenav-router route --data ../data/bremen.snr \
    --from 53.0793,8.8017 --to 53.0870,8.8130 --side right --lang de
```

Example output (Bremen Hbf to an address on Elisabethstraße, `--side left`):

```
3.0 km , 5 min  (computed in 3.5ms)
  ...
  7. Rechts abbiegen auf Vegesacker Straße  (160 m)
  8. Rechts abbiegen auf Elisabethstraße  (200 m)
  9. Sie haben Ihr Ziel erreicht. Es befindet sich links.
```

With `--side right` the same destination is approached from the other end of Elisabethstraße.

Run the tests (the integration tests need `data/bremen.snr`, built as above):

```sh
cargo test --release
```

## Search usage

The index is built by tachyon itself, straight from the same extract (Oberbayern: 4 s, 32 MB):

```sh
cargo install --git https://github.com/marselnenaj/tachyon --rev aa3ba1eb412c8d7c218103801b9a7579187578d4
tachyon build --pbf data/oberbayern-latest.osm.pbf --cc de --out /tmp/idx && mv /tmp/idx/de.idx data/oberbayern.idx

cd search && cargo build --release
./target/release/sidenav-search query --data ../data/oberbayern.idx --near 48.05,10.88 Plinganserstr 134 München
```

```
 1. Plinganserstraße 134, 81369 München  [Address, place=house]
    --to 48.102800,11.540450 --target-street "Plinganserstraße"
```

The second line is what to pass to `sidenav-router route`. For a house number, search returns the address point at
the front of the building, not the building's centre, and the street it belongs to, so the route ends on that
street. Typos work (`plingansr 134`). `reverse --at LAT,LON` lists what is at a point.

### Your own corrections

The map can lack a stop sign or have a wrong one. Put such local knowledge in a corrections file: in the app under
"Menü" → "Korrekturen" (load it from a web address or edit it on the phone), on the command line with `--corrections`.
Shared corrections are published with the page:
[corrections.toml](https://engrin.github.io/sidenav/corrections.toml) (source: `site/corrections.toml`). It is matched by position and direction of travel, so it keeps working after you rebuild a region from
a newer extract:

```toml
[[correction]]
kind    = "stop"                 # stop | give_way | signals | none | delay | avoid
at      = [48.05375, 10.87182]   # where the sign / stop line is
heading = 180                    # direction of travel it applies to; optional
note    = "stop line visible in the DOP40 aerial photo"
```

`none` says there is no sign (overriding OSM), `delay` adds `seconds`, `avoid` keeps the route off that road. A
correction that matches no road is reported. Consider adding what you find to OpenStreetMap as well (from your own
knowledge or open imagery, never from Google).

Travel times include waiting at junctions: stop sign 6 s (8 s turning left), give way 3 s, traffic lights 12 s.
Without a mapped sign, entering a roundabout or joining a more important road counts as giving way.

`--target-street` names the street of the destination address (e.g. `--target-street "Plinganserstraße"`). The route
then ends on that street, even when another road is closer to the destination point, which happens with buildings
that stand back from their street. Without it, the nearest street is used.

`--optimize time` (default) finds the fastest route, `--optimize distance` the shortest; turn rules, the destination
side and the turnaround rules apply to both. `--start-side right|left` says which side of the street the car is parked
on at the start, so the route sets off in the direction it is facing.

`--side` is `right`, `left` or `any`. The side is worked out from where the destination point lies next to the
street (e.g. a house or address position), so choose a destination off the road centreline.

## Licences and attribution

SideNav is licensed under the GNU Affero General Public License, version 3 only (`AGPL-3.0-only`, see
[LICENSE](LICENSE)). engrin is the proxy under section 14 of the license and may publicly accept later versions of the
AGPL for SideNav.

Third-party parts keep their own licences:

- Map and routing data: © OpenStreetMap contributors, ODbL. Data files built from OSM are derived databases under the ODbL.
- Live traffic ("Verkehrsmeldungen (online)"): fetched from the Autobahn GmbH des Bundes (`verkehr.autobahn.de`),
  which publishes no licence for it; shown "ohne Gewähr", not stored or passed on. The test fixtures in
  `bridge/tests/autobahn/` are made up in its format; they hold none of its data.
- tachyon: MIT.
- Rust crates used by router, search and bridge: MIT, Apache-2.0, BSD, Zlib or Unicode-3.0 (permissive).
- Android app: AndroidX / Jetpack Compose (Apache-2.0), MapLibre Native (BSD-2-Clause). The app lists them under
  "Lizenzen".
- Map labels: the Barlow font (SemiBold, Bold) by The Barlow Project Authors, [jpt/barlow](https://github.com/jpt/barlow),
  SIL Open Font License 1.1. It is bundled as MapLibre glyphs (`android/app/src/main/assets/map/fonts`, Unicode
  ranges 0-511 and 8192-8447 only), converted with `build_pbf_glyphs` from
  [stadiamaps/sdf_font_tools](https://github.com/stadiamaps/sdf_font_tools) (BSD-3-Clause, not part of the app). The
  map's POI icons are drawn by the app itself.
