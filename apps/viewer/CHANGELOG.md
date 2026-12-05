# Changelog

All notable changes to the viewer are documented in this file. The viewer has its own versions and `viewer-v*` tags.

## Unreleased

- Skeleton: theme, icons and base widgets, panels as tiles, timeline, opening a log by file picker or drag and drop, on the desktop and the web
- DJI API key in the settings, kept in the system keychain on the desktop (else `DJI_API_KEY`) and in the browser's local storage on the web; an encrypted log opened without a key opens the settings, and opens itself once the key is saved; a debug build keeps the key in a file readable by the user only, as the keychain would ask to allow each new build
- Map: vector basemap from OpenFreeMap in the theme's colors with relief and contour lines from Mapterhorn, the track colored by speed or height with its legend, takeoff and landing points, the home point at the playhead (it can move during a flight), the aircraft at the playhead with its heading, a click on the track to seek, the map following the aircraft while playing, and the tiles' credits
- Charts: height, speed, battery and distance to home, one per panel that can be tabbed, split and moved, sharing the zoom of the time, the pointer and the playhead; the values at the playhead above each, or under the pointer with a dot on each line, a click or a drag of the playhead to seek, and a min-max downsampling so that long flights draw fast with their peaks
- States: a panel of lanes on the time axis of the charts, as in Rerun, with the flight mode, the return to home, in air or on ground, the motors, the mode switch, the gimbal, the position source, RTK and the warning flags, each value colored by its meaning and named inside its span, the value and its times on hover; the flight mode at the playhead in the telemetry
- Arrow keys to step through the events, and with Shift through the changes of flight mode
- Units: metric with m/s or km/h, or imperial (feet, mph, miles), chosen in the settings and kept between launches, in the charts, the telemetry and the map legend; the settings open from a settings icon
- Attitude: a panel of the aircraft at the playhead drawn in 3D, seen from behind so that its pitch and roll show, over a compass ring that turns with its heading, with its camera as a pinhole aimed by the gimbal, and the pitch, roll, heading and gimbal pitch under it
- Timeline tooltips: the time under the pointer, or the event near it in the color of its severity, at once and while dragging, with a mark on the bar; no more ticks of the events above the bar nor bands of the flight phases
- Playback speed: chosen in a dropdown, from 0.25× to 10×
- Map controls: dropdowns for the basemap, the colors of the track, the part of it shown and the sticks
- Basemap: Map, Terrain (the map with its relief) or Satellite from Esri World Imagery with its credit, chosen over the map and kept between launches
- Track: a dashed line in its colors across the gaps in the log, when the radio drops frames, and across frames without position: the aircraft went from one side to the other by a way the log does not tell
- Flown part: the full track or only the part flown up to the playhead, growing while it plays
- Sticks: the two sticks of the remote controller at the playhead over the bottom of the map, as in mode 2, shown or hidden and kept between launches
- Theme: the system's, followed when it changes, light or dark, chosen in the settings and kept between launches; the map, the charts and the colors of the channels have their own light versions, and the track keeps a dark edge on satellite imagery
- Layouts: tabs in the top bar, each with its own panels, made empty or from a template (Flight, Charts, Map), renamed by a double click, reordered by a drag, duplicated, reset or deleted with an undo; panels added from a catalog by the `+` of each group of tabs, or from the cards of an empty layout, closed or moved to another layout; a group of tabs shown alone over its layout and back; ⌘1 to ⌘9 and ⌘T; kept between launches, and restored to the default ones from the settings
