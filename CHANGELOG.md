# Changelog

All notable changes to SideNav are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.17] - 2026-12-29

### Added

- Driving: small pictograms next to signposted destinations on the card and in "Schritte der Route" where the sign
  has one: airport, industrial area, motorway, Kraftfahrstraße, town centre, parking, hospital and stadium.

### Changed

- Driving: the card shows at most two destinations, like the voice, and never grows beyond three lines under the
  distance; long names are cut with "…".
- Driving: shorter announcements at forks and motorway junctions, read like the sign: "Am Dreieck München-Süd-West
  links halten, A 96 Richtung Lindau und Memmingen" instead of "… und auf der A 96 Richtung Lindau und Memmingen
  bleiben".
- The date shown with a map under "Karten" ("Stand") is now the date of its OSM data; for maps from Geofabrik that
  is usually one day earlier than before (Geofabrik publishes after midnight).

### Fixed

- Driving: at a motorway fork or exit that leaves nearly straight on (A 92 at Dreieck München-Flughafen) the card
  shows a keep-right or keep-left arrow for the side the route takes, matching "rechts halten"/"links halten" and
  the lanes, instead of a straight arrow.
- Driving: destinations that only repeat the exit's or the road's name are left out of the card, the text and the
  voice ("Ausfahrt Rasthof Holledau" without "Richtung Holledau", "Ausfahrt 26 Landsberg-Ost" without "Landsberg am
  Lech-Ost").
- New maps are no longer held up for a day when Geofabrik refuses the build server: the build waits longer and
  then takes the same region from geo2day.com.

## [0.16] - 2026-12-29

### Added

- Driving: motorway exits come with their number, name and the destinations on the signs, on the card and spoken:
  "In 1000 Metern Ausfahrt sechsundzwanzig, Landsberg-Ost", "Am Dreieck München-Süd-West links halten und auf der
  A 96 Richtung Lindau und Memmingen bleiben", "Leicht rechts abbiegen auf die A 96 Richtung Lindau". The card shows
  the exit number in a blue badge, the junction's name, road numbers such as "A 99" and the destinations ("Lindau /
  Memmingen"); "Schritte der Route" lists them too. At most two destinations are spoken.

### Changed

- Maps have a new format (7) with the signposts. New maps are built by the Maps workflow after this release and
  offered under "Karten" ("Aktualisieren"); until you download them, the maps you have keep working, without exit
  numbers and destinations.

## [0.15] - 2026-12-25

### Added

- Driving: when a new route is in use, the voice says so once and goes straight on with its first instruction:
  "Route wurde neu berechnet." after leaving the route, "Wegen Stau neue Route." or "Wegen Sperrung neue Route."
  after a new jam or closure. A new route that is the same as the old one is not announced, an instruction already
  given is not repeated, and off the route the sentence comes at most every 30 seconds.

### Fixed

- Lane advice where the motorway loses a lane at an exit: driving west on the A 96 at Gilching-West, where the
  right one of the three lanes leads only to the exit and two go on, "Links halten, weiter auf A 96" now comes with
  "die zwei linken Spuren". Exits whose exit lane is added before them (most exits and rest areas) stay silent.

## [0.14] - 2026-12-25

### Changed

- Driving screen: the map zooms smoothly with your speed, showing about 40 seconds of road ahead (closer in town,
  further out on the motorway), and closes in on the next turn or exit before you reach it. The camera glides along
  instead of jumping once a second, turns into a bend shortly before it, and the car sits lower on the screen
  (still above the street name). Zooming the map with two fingers keeps your zoom for 15 seconds while the map
  follows on; moving the map stops following for 15 seconds.

## [0.13] - 2026-12-22

### Changed

- Driving screen: the car arrow on the map is 1.5 times as big.

### Fixed

- Lane advice at motorway junctions where your motorway goes on: driving west on the A 96 at Dreieck München
  Süd-West, "Links halten, weiter auf A 96" now comes with the lane strip "die zwei linken Spuren" (the two right
  lanes go onto the A 99). Before, staying on the motorway past a ramp gave no instruction and so no lane advice;
  now it does where the ramp leads onto another motorway and the map has lanes only for it. Exits to towns and rest
  areas stay silent.
- No more "Links halten" where the street simply goes on with all its lanes and a narrower road branches off: driving
  north on Plinganserstraße in München at the Mittlerer Ring, both lanes go straight on while the one-lane B 11
  leaves to the right, so the instruction to keep left (as if to change into the left lane) is gone.

## [0.12] - 2026-12-20

### Added

- Driving screen: the street you are on and the town in a pill above the bottom bar. The street follows your
  position along the route, so it also changes where the road only changes its name (Oberanger, Lindwurmstraße);
  on motorways without a name it shows the number ("A 96").
- Driving screen: a route overview button above the voice button; it shows the rest of the route for 8 seconds,
  then the map follows the car again (tap again to return at once).
- Driving screen: a "…" button with Routenübersicht, Sprachausgabe, Verkehr, "Korrektur hier melden" (opens
  "Korrekturen" with a new entry at the current position and direction), the remaining steps of the route and
  "Navigation beenden".

### Changed

- Driving screen: the destination side is a small amber button ("Ziel R" / "Ziel L") on the left of the bottom bar
  that shows the arrival screen; the "Beenden" button is gone (end the drive from the "…" menu or with Back).
- The speed below the limit sign turns red from 3 km/h over the limit (was 5 km/h).

### Fixed

- The map's compass was hidden behind the manoeuvre card; it now sits above the buttons on the right.

## [0.11] - 2026-12-17

### Added

- Live traffic, best effort: with "Verkehrsmeldungen (online)" switched on (menu "Verkehr", on by default; the screen
  shows the time of the data and how many reports are in use) the
  app fetches jams and closures on the region's motorways from the Autobahn GmbH des Bundes when a route is computed
  and every 5 minutes while driving. Routes avoid closed carriageways and ramps and count the reported delay of jams,
  spread along the jam, so a route that joins it half-way counts the rest;
  the route overview shows the delay included ("inkl. 15 Min Stau") and the time of the data, and jams on the route
  are drawn red on the map. A new jam or closure ahead on the route gives a new route. Without internet the app
  routes as before. The data comes without a published licence and "ohne Gewähr" (see "Lizenzen").

## [0.10] - 2026-12-16

### Changed

- The downloadable maps are rebuilt daily (when Geofabrik has a newer extract) instead of monthly.

### Fixed

- Switches that are off are now clearly visible on the dark background; "Fahrspur ansagen" greys out as a whole
  while voice output is off.
- The example in "Korrekturen" no longer ends with a stray `\"`.
- Routes avoid turns that the lane arrows on the map do not allow (e.g. at Gabelsbergerstraße / Oskar-von-Miller-Ring
  in Munich), so the lane advice there now names the right lanes.
- Routes no longer end with "Bitte wenden" right at the destination when the address lies beyond the end of a
  street; at the end of a dead end the arrival names no side.

## [0.9] - 2026-12-15

### Added

- Lane advice: where the map has lane arrows, "Fahrt" shows the lanes before the next manoeuvre under the manoeuvre
  card, the lanes to take in white, and the announcement before the turn says which to use ("Die linke Spur
  benutzen", "Beide Spuren"). When the next manoeuvre follows at once, it picks the lanes that suit both. Needs maps
  in the new format 6.
- "Sprachausgabe" → "Fahrspur ansagen": switch off the spoken lane advice; the lanes still show while driving.
- Search by postcode: typing a postcode alone ("86929") lists its towns, from three digits on while typing. Needs
  maps in the new format 6.

### Fixed

- Routes no longer turn around through a petrol station forecourt, car park or drive-through, nor cut through one;
  a destination inside one is still reached. Needs maps in the new format 6.
- Search with a town that is also a county ("Hauptstraße 1 Dachau", "Rathaus Landsberg") no longer lists the
  villages of the county first: the town's own results come first, and when the town does not have the street,
  "Wohin?" says "Straße nicht gefunden – Ort" and offers the town.
- After an app update that needs maps in a new format, SideNav says "Neue Karte nötig" and offers the download
  instead of a dead end ("Kartendaten defekt"), and "Karten" offers "Aktualisieren" even when the new maps carry
  the same date as the installed ones.
- Spoken fork onto another road: "links halten und auf die Brudermühlstraße fahren" instead of "links halten auf
  die Brudermühlstraße".

## [0.8] - 2026-12-15

### Added

- "Korrekturen": a "Korrekturen verwenden" switch turns your map corrections off (routes then use the map alone,
  the file is kept) and on again; "Alle löschen" deletes the corrections file from the phone.

### Fixed

- Routes no longer turn around through the gap in the middle of a dual carriageway on main roads (announced as
  "Wenden"); on smaller dual carriageways such a turnaround counts as a U-turn and is only used when it saves a
  long detour.
- The shortest route avoids farm tracks as much as the fastest one does, so it less often ends on a track instead of
  the street with the destination on the chosen side.

## [0.7] - 2026-12-14

### Added

- Recent destinations: "Wohin?" lists the last 15 destinations you computed a route to, with the side you chose,
  while the search field is empty. One tap computes the route again; long press or ⋮ removes an entry.
- Favourites: star a destination on the route overview or from the recent list and give it a name ("Zuhause",
  "Arbeit" or your own). Favourites are listed above the recent destinations and can be renamed or removed.
  Destinations outside the installed map are shown greyed.
- "Menü" → "Kartenansicht": keep the map always light ("Hell") or always dark ("Dunkel") instead of switching by
  itself ("Automatisch", the default).
- In tunnels the position keeps moving along the route at your last speed (for up to 3 minutes), so the map,
  distances and announcements carry on; "Kein GPS-Signal – Position geschätzt" shows meanwhile. When GPS returns,
  the position follows it again without computing a new route.
- Search when the exact address is not in the map: for a missing house number, "Wohin?" offers the nearest known
  number on the same side of the street, then the street, marked "Hausnummer 37 nicht gefunden – nächste: 35" or
  "… – Straße"; for a street the town does not have, the town ("Straße nicht gefunden – Ort") and the street in other
  towns. The note also shows on the route overview. A street or town has no side, so it is routed with any side.
- "Fahrt" shows the posted speed limit as a round sign above your speed, also in "Simulieren" and while the
  position is estimated in a tunnel. When you drive more than 5 km/h above it for a few seconds, the speed box turns
  red (no sound). Where the map has no limit, no limit (motorways) or walking pace, no sign shows.

### Fixed

- Route instructions: no more "Geradeaus weiterfahren" where a road only changes its name, and no extra
  instruction where the road just bends at a junction (for example right after a turn).
- Turning round: "Am Straßenende wenden" at the end of a dead end, "Bitte wenden" without a street name elsewhere,
  and "Wenn möglich bitte wenden" at the start when the route begins in the other direction.
- Spoken instructions read more naturally: "die Ausfahrt Richtung Ammerseestraße nehmen", "im Kreisverkehr die
  zweite Ausfahrt auf die Landsberger Straße nehmen", "links halten und auf der A 96 bleiben", "auf die Straße
  Am Anger" (names starting with a preposition), and road numbers such as "MÜ 22" and "B 2R" are spoken properly.
- Search no longer lists unrelated streets of a town when the typed street is not there, nor puts bus stops and
  platforms first ("Allianz Arena": the car park before the bus stop); "Landsberg Bahnhof" finds the station first.

## [0.6] - 2026-12-13

### Added

- Map labels: street names, road numbers (A 96, B 11, St 2054), names of towns, villages and suburbs, and icons for
  petrol stations, charging stations, car parks and supermarkets. The route line stays visible under the labels.
- A light map by day. The map turns dark by itself at dusk (worked out on the phone from the position and date), in
  tunnels and car parks (the phone's light sensor, or no GPS while driving), and light again shortly after. The rest
  of the app stays dark.

## [0.5] - 2026-12-12

### Added

- Turn-by-turn navigation ("Losfahren"): the map follows and turns with the car, the next turn is shown large with
  its distance and street, a "Danach" line shows a turn that follows right after, and the bottom bar shows arrival
  time, time and distance left and the destination side. Leaving the route computes a new one.
- German voice announcements with the phone's offline voice: about a minute before a turn, again about 20 seconds
  before, "Jetzt …" at the turn, "Danach …" for a quick second turn, the destination side shortly before arriving,
  and the arrival. Road numbers are spoken as words ("B elf"). Music gets quieter while it speaks.
- Navigation keeps running with the screen off or another app in front (notification "Navigation läuft").
- "Simulieren" plays a route on the phone, to see and hear the guidance before driving (×1, ×2, ×4).
- "Sprachausgabe" screen (in "Menü"): announcements on or off, which offline voice is used, a test announcement.
- Arrival screen showing the destination side.

## [0.4] - 2026-12-11

### Added

- "Korrekturen" screen (in the new "Menü"): load your map corrections (missing stop signs, give-way signs, lights,
  delays, closed roads) from a web address, or edit them on the phone. Each entry is checked against the map, and
  entries that lie on no road are listed. The address starts with the project's shared file, which holds the stop
  sign in Penzing that OpenStreetMap lacks.
- The public page lists the shared corrections next to the maps, with a download link.

### Changed

- "Karten" and "Lizenzen" moved into "Menü".

## [0.3] - 2026-12-11

### Added

- Choose the start by hand ("Start" → "Ändern"): plan a route from any address, without GPS. "Mein Standort
  (GPS)" switches back.

## [0.2] - 2026-12-11

### Added

- App icon: a navigation arrow, half blue (the route) and half amber (the destination side), with a version
  for Android's themed icons.
- "Karten" (maps) screen: download a region (routing, search and map) inside the app, with progress, checksum
  verification, updates and deletion. Downloads continue when the app is closed.
- Public page with the app, the maps and a map list the app reads: https://engrin.github.io/sidenav/

### Changed

- The app now has the internet permission, used only to download maps. Search, routing and the map still run
  offline.

## [0.1] - 2026-12-11

First build of the app for testing on the phone. Search and the route overview work; turn-by-turn guidance and
voice are still missing.

### Added

- Routing that respects the destination side: choose right, left or any, and the route approaches the destination
  from the matching direction. If the side cannot be reached (one-way street, no place to turn), the route says so.
- Offline address search for a region, with the destination's street passed to the router so the route ends on
  the right street, not on a driveway behind the building.
- Waiting times at stop signs, give-way signs and traffic lights count towards the route and the arrival time.
- Your own map corrections (`corrections.toml`) override the map data, for example a missing stop sign.
- Farms and hamlets are reached over farm tracks.
- Android app (German): destination search, side picker, route overview with fastest and shortest route, arrival
  time, the list of steps and the route on an offline map.
- "Lizenzen" (licences) screen with SideNav's licence, the OpenStreetMap credit and the licences of all bundled libraries.
- Works fully offline: the app has no internet permission; search, routing and the map run on the phone.
- Signed release builds, so each new version installs over the previous one.

[Unreleased]: https://github.com/engrin/sidenav/compare/v0.17...HEAD
[0.17]: https://github.com/engrin/sidenav/compare/v0.16...v0.17
[0.16]: https://github.com/engrin/sidenav/compare/v0.15...v0.16
[0.15]: https://github.com/engrin/sidenav/compare/v0.14...v0.15
[0.14]: https://github.com/engrin/sidenav/compare/v0.13...v0.14
[0.13]: https://github.com/engrin/sidenav/compare/v0.12...v0.13
[0.12]: https://github.com/engrin/sidenav/compare/v0.11...v0.12
[0.11]: https://github.com/engrin/sidenav/compare/v0.10...v0.11
[0.10]: https://github.com/engrin/sidenav/compare/v0.9...v0.10
[0.9]: https://github.com/engrin/sidenav/compare/v0.8...v0.9
[0.8]: https://github.com/engrin/sidenav/compare/v0.7...v0.8
[0.7]: https://github.com/engrin/sidenav/compare/v0.6...v0.7
[0.6]: https://github.com/engrin/sidenav/compare/v0.5...v0.6
[0.5]: https://github.com/engrin/sidenav/compare/v0.4...v0.5
[0.4]: https://github.com/engrin/sidenav/compare/v0.3...v0.4
[0.3]: https://github.com/engrin/sidenav/compare/v0.2...v0.3
[0.2]: https://github.com/engrin/sidenav/compare/v0.1...v0.2
[0.1]: https://github.com/engrin/sidenav/releases/tag/v0.1
