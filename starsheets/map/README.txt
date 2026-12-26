The world map in Photos > Places

world-6-<version>-<checksum>.pmtiles ("Cities") comes with Starbase. It holds the whole world up to
level 6: countries, regions, cities and larger towns, main roads, water, parks and glaciers.
world-8-... ("Towns") and world-10-... ("Villages") hold more of the same, up to levels 8 and 10; the
owner of a server can download one under Map detail in Settings > Photos. Starbase draws it on your own server; the
map needs no internet, no account and no key, and nobody else learns which places you look at.

Made from OpenStreetMap: (c) OpenStreetMap contributors, https://www.openstreetmap.org/copyright
The far zooms also use Natural Earth (public domain).

The map file is a database made from OpenStreetMap's. It is available under the Open Database
License 1.0, the text of which is in LICENSE-ODbL-1.0.txt. You may use, change and share it, also
the changed one, as long as you name OpenStreetMap and keep the same licence. Starbase itself has
its own licence (MIT or Apache 2.0), which doesn't cover the map file.

How it is made: starsheets/scripts/worldmap-tiles.py in https://github.com/DomeShifter/Starbase
takes levels 0 to 6, 8 or 10 of a dated build of the Protomaps basemap (https://protomaps.com, also made from
OpenStreetMap under the same licence) and leaves out what Starbase doesn't draw. Nothing else is
changed. The files are kept in this project's releases named map-YYYY-MM; starsheets/map/maps.json
lists each one with its size and checksum.

The format is PMTiles 3 with Mapbox Vector Tiles, both open: other map programs read it too.
