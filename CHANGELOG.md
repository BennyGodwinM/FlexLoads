# Changelog

## Unreleased

- The dynamic gust response of a flexible aircraft is now checked against a published solution: the example aircraft of NACA Report 1010 (Houbolt, 1951) in a sharp-edged gust. Deflections and peak wing bending agree within 3 %. The validation suite has 48 checks (was 44).

## 1.1.0

- New for fixed-wing projects: dynamic gust response. The aircraft is flown through the design gust in time with the wing free to vibrate, at VB, VC and VD of every mass case and altitude. The Gust Response page, the findings, the report and the JSON and CSV exports set the result next to the quasi-steady gust cases. The load cases, the envelope and the margins of safety are unchanged.
- Design Criteria has two new settings: Dynamic gust response (on) and Gust gradient (12.5 chords). Older project files open with these values.
- The validation suite has 44 checks (was 40): Pratt's gust factor at three mass ratios, and the static limit of a slow gust.
- The programs now carry their product name, version and description, shown under Properties > Details in Explorer.

## 1.0.2

- The installer downloaded by an update is now removed on the first start after updating.

## 1.0.1

- Without OpenGL 2.0 the workbench and the installer now explain the problem instead of closing silently.
- The installer's folder picker now opens over the setup window.
- Installers downloaded by earlier updates are removed from the temporary folder at start-up.

## 1.0.0

First version.

- Fixed-wing aeroelastic loads: flexible trim, envelope cases, margins, divergence, aileron reversal, flutter.
- Rotor and multirotor loads: rotating flap-bending blades with pre-cone, hover and forward-flight air loads, trim, blade, hub and arm loads, fan plot.
- Workbench with ribbon, model tree, 3D view, plots, findings, dark OLED and light themes, tutorials and the full guide.
- Open model: planform and property tables, any rotor layout, custom criteria and user load cases.
- Three worked examples from published data (regional turboprop, hingeless helicopter, heavy hexacopter), with a write-up and a walkthrough video.
- Export to JSON, CSV, Nastran bulk data and HTML; connector profiles (AVIDES, ORION and ALDER formats are assumed, not verified).
- Command-line runner, validation suite of 40 checks, guide site generator.
- Per-user installer and uninstaller; update check against GitHub releases.
