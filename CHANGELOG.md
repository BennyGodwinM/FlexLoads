# Changelog

## Unreleased

- The dynamic gust response of a flexible aircraft is now checked against a published solution: the example aircraft of NACA Report 1010 (Houbolt, 1951) in a sharp-edged gust. Deflections and peak wing bending agree within 3 %.
- New for fixed-wing projects: tuned gust lengths. With the setting switched on, each gust speed is flown through twelve 1 - cosine gusts with gradient distances from 30 ft to 350 ft, each with the design gust velocity of 14 CFR / CS 25.341(a). The Gust Response page, the findings, the report and the exports show the worst gust length and the largest loads along the span. The aircraft heaves but does not pitch, so treat the loads of the longest gusts with caution. The load cases, the envelope and the margins of safety are unchanged.
- Design Criteria has three new settings: Tuned gust lengths (off), Landing / take-off weight and Zero-fuel / take-off weight (both 1). Older project files open with these values. The regional transport template and the ATR 72-600 class example have the sweep switched on.
- New setting Solver Settings > Lift build-up for the gust response: two-dimensional sections (as before, the default) or R. T. Jones' functions for a finite wing, interpolated by aspect ratio. On the aspect-ratio-10 aircraft of NACA Report 1010 the two differ by 3 % in peak wing bending.
- Corrected in the guide: the three-term gust lift function is R. T. Jones' (NACA Report 681), not Sears and Sparks'; and the 18 % difference from NACA Report 1010 with the default lift functions is explained properly in the limits and validation chapters.
- New export file `gust_tuned.csv`; `gust_response_stations.csv` has three more columns at the end, and each entry of `gust_response` in the JSON file has a `tuned_gust` member.
- Changed: the finding that compares the dynamic gust with the static envelope now compares magnitudes, as the margins of safety do. A gust load of the opposite sign that is smaller than the largest enveloped load at that station is no longer reported.
- The validation suite has 51 checks (was 44): four for the flexible aircraft of NACA Report 1010, and three that check the gust velocities of the rule.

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
