# User guide

FlexLoads estimates the structural loads of a flexible aircraft over its whole flight envelope and checks the structure against them. It covers fixed-wing aircraft (static aeroelastic loads, margins, flutter, divergence, aileron reversal) and rotorcraft of any layout (blade loads, margins, fatigue strain, resonance, airframe arms). This guide explains how to use it; the theory chapters explain what it computes.

## 1. Installing and updating

### Installing

Run `FlexLoads-<version>-setup.exe`. The installer needs no administrator rights and no internet connection. It contains everything FlexLoads needs:

| Installed item | Purpose |
| --- | --- |
| `FlexLoads.exe` | The workbench |
| `flexloads-cli.exe` | The same solver for scripts and batch runs |
| `examples` | Project files for every template and for the three worked examples |
| `docs` | This guide and the theory chapters as web pages (open `docs\index.html`), with the Markdown sources in `docs\markdown` |
| `LICENSE.txt` | The MIT license |
| Uninstaller | Listed under Windows Settings, Installed apps |

FlexLoads has no runtime to install: no .NET, no Visual C++ redistributable, no Python. It needs 64-bit Windows 10 (version 1803 or later) or Windows 11 and a graphics driver with OpenGL 2.0 or later, which every supported Windows graphics driver provides. The installer checks the Windows version before copying anything and tells you if it is too old. Its own window is drawn the same way as the workbench, so if the installer appears, the workbench will too.

Some virtual machines and remote desktop sessions offer no OpenGL 2.0. The workbench then says so and closes: update the graphics driver. `flexloads-cli.exe` needs no graphics, and `/S` (below) installs without a window.

The default location is `%LOCALAPPDATA%\Programs\FlexLoads`, for the current user only. The Start-menu shortcut, the desktop shortcut and the entry under Installed apps are each optional. Installing over an existing copy updates it in place.

For unattended installation:

```
FlexLoads-1.2.0-setup.exe /S                    install silently with the defaults
FlexLoads-1.2.0-setup.exe /S /D=C:\Tools\FL     silently into a chosen folder (/D= goes last)
FlexLoads-1.2.0-setup.exe /S /desktop           also put a shortcut on the desktop
FlexLoads-1.2.0-setup.exe /S /noshortcuts       no shortcuts at all
FlexLoads-1.2.0-setup.exe /S /noregister        no entry under Installed apps
FlexLoads-1.2.0-setup.exe /uninstall            remove FlexLoads (add /S for no window)
```

A silent run ends with exit code 0 on success, 1 on failure and 2 for an unknown switch; what it did is written to `%TEMP%\FlexLoads-setup.log`.

### Uninstalling

Use Windows Settings > Apps > Installed apps, or run `uninstall.exe /uninstall` from the installation folder. The uninstaller removes exactly the files, shortcuts and registry entry the installer created, from a list written at installation time. Anything else in the folder stays, so a project saved next to the program is safe.

Your projects are never touched by installing, updating or uninstalling. Your settings are kept as well, unless you tick the box in the uninstaller (or pass `/purge`).

### Updating

Learn > Check for Updates asks GitHub for the latest release of the project and compares it with the version you are running. If a newer release carries an installer, FlexLoads offers to download it and then to run it; the installer replaces the program files in place.

- The check contacts `api.github.com` and sends only the repository name. Nothing is downloaded until you ask.
- The check signs in to nothing, so it sees **public** releases only. While the project repository is private the check reports that no release was found.
- The release source is a setting (`owner/repository`), so a fork or an internal mirror can serve updates instead.
- Checking at start-up can be switched off in the same dialog.

## 2. The workbench

The window follows the layout of the established engineering pre- and post-processors.

| Area | What it holds |
| --- | --- |
| Ribbon | Every command, grouped in tabs, each with an icon and a tooltip |
| Model Browser (left) | Everything that defines the analysis, as a tree; a badge shows the key value of each item |
| Centre pages | The 3D view and one page per result type |
| Properties (right) | The values of the item selected in the browser, and a summary of the selected load case |
| Bottom panel | Messages, Findings and the Load Cases table |
| Status bar | Progress, run statistics, units and reference values |

### Ribbon tabs

| Tab | Contents |
| --- | --- |
| Home | New, Open, Save, Run Envelope, Stop, Findings, Governing Case, Report, Tutorials |
| Model | One button per model item, Import Stations, Check Model |
| Analysis | Run, Solver Settings, Criteria, Check Model, Validation Suite |
| Results | One button per result page, Case Table, Previous / Next Critical, Governing Case, Report |
| Interfaces | Tool connectors, exports (Neutral JSON, CSV Tables, NASTRAN Deck, Report), station-table import |
| View | Orientation, display options, contour quantity, light or OLED dark theme |
| Learn | Guides, guided tutorials, Validation Suite, Check for Updates, About |

The Model and Results tabs change with the vehicle type, so a rotorcraft project shows rotor commands and rotor result pages.

### Keys and mouse

| Input | Action |
| --- | --- |
| F5 | Run the envelope |
| Esc | Stop a running analysis |
| F6 | Step to the next critical load case |
| F1 | Open Getting started |
| Ctrl+N, Ctrl+O, Ctrl+S, Ctrl+Shift+S | New, Open, Save, Save As |
| Drag in the 3D view | Rotate |
| Right-drag | Pan |
| Wheel | Zoom |
| Double-click | Fit to the window |
| Hover the wing or blade | Read the values at that station |
| Click a plot marker or table row | Select that load case everywhere |

One load case is selected at any time. Every page, the 3D view and the Properties summary follow it.

### Theme

View > Appearance switches between the light theme and the OLED dark theme, which uses true black backgrounds with thin separators. The dark theme is the default and the choice is remembered.

## 3. The workflow

1. **Start from a template.** Home > New lists them: regional transport, light aircraft, HALE UAV, Goland wing, light helicopter, quadcopter, hexacopter, followed by the three [worked examples](examples.md) built from published data on real vehicles. A template is a starting point; nothing in it is fixed.
2. **Edit the model.** Select an item in the Model Browser and change its values in Properties. Hover a label for its meaning and unit. Numbers can be typed or dragged.
3. **Check the model.** Model > Check Model reports anything that cannot be analysed.
4. **Run.** F5. A fixed-wing envelope of several hundred cases with flutter sweeps takes under a second; a rotor envelope about a second.
5. **Read the findings.** They are listed most severe first and each one names its load case. Click a finding to jump to it.
6. **Explore.** The result pages show the same data from different angles.
7. **Iterate.** After any change the status bar shows that results are out of date. Run again.
8. **Hand over.** Write a report, export the loads, or send them through a connector.

## 4. Fixed-wing model

| Browser item | What you define |
| --- | --- |
| Project | Name, description and vehicle type |
| Wing planform | Span and either a single trapezoid or a station table; section lift-curve slope, Cm0, CL max and the elastic-axis position |
| Wing structure | Stiffness source (sized wing box, root and tip values, or station table), box geometry, material, buckling data, section inertia |
| Fuel tanks | Span limits of the tank and the chordwise position of the fuel |
| Point masses | Engines, stores and tip tanks: mass, span station, chordwise offset, pitch inertia |
| Aileron | Span limits, chord fraction and design deflection |
| Tail and fuselage | Whether a balancing surface exists and its arm (negative for a canard). For pitch freedom in the gust response: tail area and lift slope, fuselage length and diameter, the radius of gyration in pitch, and the neutral point if you have it (0 has it estimated) |
| Design criteria | Certification basis or custom load factors, VC, VD, MC, MD, CL limits, altitudes, gust velocities, the dynamic gust response and its gradient distance, the tuned gust lengths and their two weight ratios, pitch freedom in the gust response, whether the dynamic gust loads join the envelope, required aeroelastic margin, which case families to generate |
| Mass cases | Gross mass, wing fuel and centre of gravity for each loading; each can be switched off |
| Mission profile | Flight segments with altitude, Mach number, mass and fuel |
| User load cases | Your own flight points |
| Solver settings | Number of strips and modes, aerodynamic method, Mach cap, lift build-up in the gust response, structural damping, flutter sweep range |
| Tool connectors | Export profiles for other tools |

**Station tables.** Interfaces > Station Table imports a CSV of span fraction against EI, GJ, mass per length, section centre of gravity, radius of gyration and allowable moments, for example from a finite-element model. With a station table the structure follows your data instead of the idealised box.

## 5. Rotorcraft model

| Browser item | What you define |
| --- | --- |
| Rotor system | Control type (fixed pitch with speed control, or collective and cyclic at constant speed), nominal and maximum speed, hub type, discretisation, how the airframe is drawn |
| Blade geometry | Radius, root cut-out, pre-cone, number of blades, chords, twist or geometric pitch, section aerodynamics |
| Blade structure | Solid section of one material, or mass, EI and EA given directly; allowable and endurance strain; damping |
| Rotor layout | Position and spin direction of every rotor; quick layouts for the common arrangements |
| Arms | Whether the rotors sit on arms, and the tube, material and motor mass |
| Envelope and criteria | Maximum speed, never-exceed factor, load factors, gust, altitudes, control demand, overspeed, drag area, ultimate factor, rotor-out case, whether to generate the standard cases |
| Mass cases | Gross mass and centre-of-gravity position in layout axes |
| User load cases | Your own flight points |

All rotors of a vehicle share one blade design, speed and control type. See section 6 for what that allows and what it does not.

## 6. Defining your own vehicle

FlexLoads does not tie the analysis to a vehicle category. The vehicle type on the Project page decides only which of the two solvers runs (fixed wing or rotor) and how the airframe is drawn. Everything else is an input.

### What is free

| You can | How |
| --- | --- |
| Switch the vehicle type of any project | Project > Vehicle > Type |
| Give a wing any planform | Wing planform > Definition > Station table: add a station at each crank; forward sweep, compound taper and non-linear twist are all station tables |
| Fly without a tail, or with a canard | Tail and fuselage > Balancing surface off, or a negative arm |
| Use any number of rotors in any position | Rotor layout > Add rotor; quick layouts only fill in positions |
| Offset the centre of gravity | Mass cases > CG x, CG y; thrust is shared to balance about it |
| Carry rotors on arms or not | Arms > Rotors are carried on arms |
| Set your own load factors and speeds | Design criteria > basis Custom; Envelope and criteria for rotorcraft |
| Choose which case families are generated | Design criteria > Generated case families; Envelope > Generate the standard cases |
| Analyse only your own cases | Switch the generated families off and add User load cases |
| Add cases to the generated set | User load cases, alongside the generated ones |
| Change every allowable and factor | Structure, blade structure, arms and criteria pages |

### Warnings, not walls

Inputs are refused only when the equations cannot be solved with them: a zero chord, a stiffness of zero, CL max not positive, fewer than one blade, a discretisation outside the solver's range. Everything else is accepted. Unusual values are reported as findings under the category Inputs after the run, for example a dive speed below cruise speed, an ultimate factor below 1, load factors that do not bracket 1 g, sweep above 45 degrees, or a nominal rotor speed above the drive limit. The run proceeds and the judgement is yours.

### What the model cannot represent

These are limits of the equations, not restrictions of the interface, and the program says so where they apply.

| Not representable | What happens if you try |
| --- | --- |
| Rotors of different designs on one vehicle (tail rotor, pusher propeller, large and small rotors) | Not enterable: one blade design per project. Analyse each rotor in its own project at its own thrust. |
| Interference between rotors (tandem overlap, coaxial, multirotor wakes) | Rotors are solved as isolated; noted on the layout page. |
| A wing and rotors together (tiltrotor, lift-plus-cruise eVTOL in transition) | Analyse the wing and the rotors as separate projects; the coupling between them is not modelled. |
| More than one lifting wing, struts, joined wings, significant dihedral or winglets | One cantilevered planar wing per project. |
| Pitch trim of a tailless aircraft | The wing carries the load; the untrimmed moment is reported. |
| Canard downwash on the wing | Ignored; the canard is a point force. |
| Yaw balance after a rotor failure | Thrust, roll and pitch are balanced; yaw is reported as not included. |
| A cranked load path | The beam is straight along the mean elastic-axis sweep. |

## 7. Results: fixed wing

| Page | Shows | Use it to |
| --- | --- | --- |
| 3D View | The wing coloured by bending moment, shear, torque, lift, margin, deflection, twist or a mode shape; deformed and undeformed | See where and how the wing is loaded |
| V-n Diagram | The manoeuvre and gust envelopes for a mass case and altitude, with every solved case as a marker | Check the envelope and pick cases |
| Spanwise Loads | Lift, shear, bending, torque, section CL, deflection and twist for the selected case against the envelope | Read a single case |
| Loads Envelope | Maximum and minimum shear, bending and torque over all cases, and the bending-torque plot at a chosen station with its convex hull | Find the cases that size each station |
| Stability | V-g and V-f curves, aileron effectiveness, and flutter, divergence and reversal boundaries against altitude | Judge aeroelastic clearance |
| Gust Response | The aircraft flown through the design gust with the wing free to vibrate: gust, load factor and root bending against time, and shear, bending and torque along the span against the quasi-steady gust case and the envelope of the quasi-steady cases. With tuned gust lengths switched on, also the peak root bending and load factor against gust length. With pitch freedom, the first plot shows the gust as an angle with the pitch angle beside it, and a chip gives the static margin and the short period | See whether the quasi-steady gust cases cover the dynamic loads, and which gust length is the worst |
| Margins | Lowest margin at every station, with the governing check and case | Find and fix a strength problem |
| Mission | The flight profile and the loads met along it | Compare in-service loads with the design corners |

## 8. Results: rotorcraft

| Page | Shows | Use it to |
| --- | --- | --- |
| 3D View | The vehicle with every rotor, blades coloured by flap bending, strain, margin or lift; coning and flapping drawn from the solution | See the loaded rotor and the layout |
| Rotor Performance | Thrust, power, speed or collective, and figure of merit against thrust and against flight speed | Check the rotor is sized for the vehicle |
| Blade Loads | Bending envelope along the blade, the selected case, strain, margin and the root moment around the azimuth | Find the governing blade case |
| Fan Plot | Blade frequencies against rotor speed with the harmonic rays and the crossings | Check resonance |
| Airframe | Plan view with the centre of gravity and the rotor the selected case loads; hub loads for every case; arm loads, stress, margin and frequency | Size the arms and read hub loads |

A case marked **rotor-limited** was solved at the highest thrust the rotor reaches, not at the load factor asked for; both values are shown. See the rotor theory chapter, section 10.

## 9. Findings

Findings are the program's conclusions, most severe first.

| Severity | Meaning |
| --- | --- |
| Error | A requirement is not met: negative margin, or flutter, divergence or reversal below the required speed |
| Warning | Close to a limit, or a condition that weakens the result: low margin, stalled disc, resonance, rotor-limited cases, questionable inputs |
| Information | Something to know: stall-limited cases, large deflection, hover performance |
| OK | A check that passed, with its lowest margin |

Each finding states the station, the load case, the numbers and, where there is a standard remedy, what to change.

## 10. Reports and interfaces

### Report

Home > Report writes one self-contained HTML file with the model summary, findings, plots and tables of the critical cases. It opens in any browser and prints to PDF.

### Export formats

| Format | Content | Vehicle |
| --- | --- | --- |
| Neutral JSON `flexloads.loads/1` | Model reference data, every case with its trim and spanwise loads, envelope, stability, findings | Fixed wing |
| Neutral JSON `flexloads.rotorloads/1` | Rotor data, every case with controls, hub loads, blade bending, strain and margins, envelope, fan plot, findings | Rotorcraft |
| CSV tables | Case table, spanwise loads per case, envelope, stability | Both |
| NASTRAN deck | A stick model of the wing with one subcase per envelope-governing case. Dynamic gust cases (DYN, TUN) are left out, because they are not balanced load sets | Fixed wing |

All files are SI by default; a connector can request US units. The JSON files name their schema, list their units and are self-describing, so they are the best starting point for a conversion script.

### Connectors

A connector profile names a tool, the format written for it, the units, an exchange folder and optionally a program to start afterwards.

**AVIDES, ORION and ALDER.** Profiles for these tools are provided and marked **unverified**. No public specification of their file formats was available when this version was written, so no native format is implemented and nothing has been tested against the tools themselves. The profiles write FlexLoads' own documented formats. To connect one: find which format the tool reads, set it in the profile, export, import on the other side and compare a few numbers with the FlexLoads report. Then tick Format verified.

## 11. Command line

`flexloads-cli.exe` runs the same solver without the window.

```
flexloads-cli selftest
flexloads-cli examples <folder>
flexloads-cli run <project> --out <folder> [options]
```

| Option | Meaning |
| --- | --- |
| `--format json, csv, nastran, all` | What to write (default json) |
| `--connector <name>` | Write through a connector profile of the project |
| `--report` | Also write the HTML report |
| `--no-stability` | Skip the flutter, divergence and reversal sweeps |
| `--us-units` | Write US customary units |

The exit code is 0 when the run has no error finding, 3 when it has at least one, and another non-zero value when the run itself failed. That makes it usable as a gate in an automated design loop.

## 12. Files and settings

| File | Location | Content |
| --- | --- | --- |
| Project | Wherever you save it, `*.flexloads.json` | The complete model, schema `flexloads.project/1`; readable and diff-friendly |
| Settings | `%APPDATA%\FlexLoads\settings.json` | Theme, release source, check at start-up |
| Update download | `%TEMP%\FlexLoads-update` | The installer of a newer release, when you ask for it |

Results are not stored in the project file; they are recomputed in a moment.

## 13. Troubleshooting

| Symptom | Cause and remedy |
| --- | --- |
| Run refuses to start | Check Model lists what cannot be solved; correct those values |
| "No load cases" | Every case family is switched off and there is no user case, or no mass case is enabled |
| Many stall-limited cases | CL max is low for the wing loading, or the design speeds are low for the load factor: the corners cannot be flown |
| Many rotor-limited cases | The rotor cannot deliver the load factor: more blade area, speed or diameter, or a lower load factor |
| Flutter speed not found | No crossing below the sweep limit; raise the sweep range under Solver settings to confirm |
| Results marked out of date | The model changed since the last run; press F5 |
| Update check finds nothing | No public release exists yet, or the repository is private |
| Blank or black window on start | Graphics driver without OpenGL 2.0; update the driver |
