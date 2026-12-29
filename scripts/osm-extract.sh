#!/usr/bin/env bash
# OSM extract of a region for the Maps workflow (.github/workflows/maps.yml). Geofabrik is the source; it sometimes
# refuses GitHub's runners for hours, so geo2day.com (daily extracts with nearly the same polygons, made from
# BBBike's planet-daily) is the fallback. Map data: © OpenStreetMap contributors, ODbL.
#
#   osm-extract.sh stamp GEOFABRIK_PATH MIRROR_PATH
#       Newest data on offer, without downloading it: prints "source=…" and "timestamp=…" (ISO, UTC). Geofabrik's
#       timestamp is the data's (updates/state.txt); geo2day's is its file's Last-Modified, an upper bound. Prints
#       nothing when neither answers.
#   osm-extract.sh fetch GEOFABRIK_PATH MIRROR_PATH OUT
#       Downloads the extract to OUT and checks it (MD5 from the source, osmium reads the whole file). Prints
#       "source=<URL>", "timestamp=…" and "date=YYYY-MM-DD" of the data in the file itself.
#
# GEOFABRIK_PATH: e.g. europe/germany/bayern/oberbayern/oberbayern (+ -latest.osm.pbf), MIRROR_PATH: e.g.
# europe/germany/bayern/oberbayern (+ .pbf). For tests: GEOFABRIK, MIRROR (base URLs), WAIT (seconds to keep trying
# Geofabrik in fetch, default 45 min) and DELAY (first pause, default 60 s, doubled up to 10 min).
set -euo pipefail
GEOFABRIK=${GEOFABRIK:-https://download.geofabrik.de}
MIRROR=${MIRROR:-https://geo2day.com}
WAIT=${WAIT:-2700}
DELAY=${DELAY:-60}
log() { echo "$*" >&2; }

# compares the file's MD5 with the first word of the .md5 file at URL
md5_ok() {
  local want
  want=$(curl -sSfL --connect-timeout 20 --max-time 60 "$2" | awk '{print $1; exit}') || return 1
  [ "$(md5sum "$1" | cut -d' ' -f1)" = "$want" ] || { log "MD5 mismatch: $1 vs $2"; return 1; }
}

case $1 in
stamp)
  if s=$(curl -sSfL --connect-timeout 20 --max-time 60 --retry 5 --retry-delay 60 --retry-all-errors \
      "$GEOFABRIK/${2%/*}/updates/state.txt" | sed -n 's/^timestamp=//p' | tr -d '\\') && [ -n "$s" ]; then
    echo "source=geofabrik"; echo "timestamp=$s"; exit 0
  fi
  log "Geofabrik did not answer, asking geo2day.com"
  lm=$(curl -sSfIL --connect-timeout 20 --max-time 60 --retry 3 --retry-delay 30 --retry-all-errors \
    "$MIRROR/$3.pbf" | tr -d '\r' | sed -n 's/^[Ll]ast-[Mm]odified: //p' | tail -1) || true
  if [ -n "$lm" ]; then echo "source=geo2day"; echo "timestamp=$(date -u -d "$lm" +%Y-%m-%dT%H:%M:%SZ)"; fi
  ;;
fetch)
  out=$4
  url=
  deadline=$((SECONDS + WAIT))
  delay=$DELAY
  while :; do
    # --speed-*: give up on a stalled download (under 100 kB/s for a minute) and try again
    if got=$(curl -sSfL --connect-timeout 20 --speed-limit 100000 --speed-time 60 -w '%{url_effective}' \
        -o "$out" "$GEOFABRIK/$2-latest.osm.pbf") && md5_ok "$out" "$got.md5"; then
      url=$got; break
    fi
    if ((SECONDS + delay > deadline)); then log "Geofabrik: giving up after $((SECONDS / 60)) min"; break; fi
    log "Geofabrik: failed at $(date -u +%H:%M:%S), next try in $delay s"
    sleep "$delay"
    delay=$((delay * 2 > 600 ? 600 : delay * 2))
  done
  if [ -z "$url" ]; then
    log "Falling back to geo2day.com"
    got=$(curl -sSfL --connect-timeout 20 --speed-limit 100000 --speed-time 60 --retry 3 --retry-delay 60 \
      --retry-all-errors -w '%{url_effective}' -o "$out" "$MIRROR/$3.pbf") && md5_ok "$out" "$MIRROR/$3.pbf.md5" \
      || { log "geo2day.com failed too"; exit 1; }
    url=$got
  fi
  # reads every block (fails on a broken file); the data's time: Geofabrik's replication timestamp in the header,
  # else (geo2day) the newest object in the file
  info=$(osmium fileinfo -e -j "$out")
  ts=$(jq -r '.header.option.osmosis_replication_timestamp // .data.timestamp.last // empty' <<<"$info")
  [ -n "$ts" ] || { log "no timestamp in $out"; exit 1; }
  log "extract from $url, data of $ts, $(stat -c %s "$out") bytes"
  echo "source=$url"; echo "timestamp=$ts"; echo "date=${ts%%T*}"
  ;;
*) log "usage: $0 stamp|fetch GEOFABRIK_PATH MIRROR_PATH [OUT]"; exit 2 ;;
esac
