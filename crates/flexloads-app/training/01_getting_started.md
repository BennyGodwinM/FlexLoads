# Getting started

FlexLoads answers one question early in an aircraft programme: **what loads does the flexible structure see across the whole flight envelope, and is anything about to break, diverge, flutter or resonate?**

It couples the air loads to the structure's own bending and twisting (a fluid-structure interaction), solves that for every corner of the flight envelope, and hands the resulting loads to your structural tools. A fixed-wing project analyses a flexible wing; a rotorcraft project analyses the elastic blades and the airframe arms of any rotor layout, from a single main rotor to a multirotor.

## The five-minute workflow

1. **Pick a starting point.** Home > New offers seven templates (four fixed-wing aircraft, a helicopter, a quadcopter and a hexacopter) and three worked examples modelled on real vehicles. The regional transport is loaded when the program starts. A template is only a starting point: every value can be changed.
2. **Describe the aircraft.** Click an item in the Model Browser on the left; its values appear in the Properties panel on the right. Hover any label for an explanation.
3. **Run.** Press **F5** or Home > Run Envelope. A few hundred load cases and the flutter sweeps finish in well under a second.
4. **Read the findings.** The Findings tab at the bottom lists what is wrong, in order of severity. Click a finding to jump to the case and the page that explains it.
5. **Look at the governing case.** The 3D View shows the deformed wing with a result contour; the other tabs show the V-n diagram, spanwise loads, the loads envelope, stability, the gust response and margins.
6. **Hand the loads on.** Interfaces exports the loads as neutral JSON, CSV tables or a NASTRAN deck, and writes them to the exchange folder of a configured tool.

## What you get

| Result | Where |
| --- | --- |
| Trimmed angle of attack, tail load, flexible lift distribution | 3D View, Spanwise Loads |
| Shear, bending and torque along the span for every case | Spanwise Loads, Load Cases table |
| Maximum and minimum loads over all cases, and which case governs | Loads Envelope |
| Margins of safety of the wing box at ultimate load | Margins |
| Flutter speed, divergence speed, aileron reversal speed | Stability |
| Gust loads with the wing free to vibrate, next to the quasi-steady gust cases | Gust Response |
| A plain-language list of structural and aeroelastic issues | Findings |

For a rotorcraft project the pages are Rotor Performance, Blade Loads, Fan Plot and Airframe, and the findings cover blade strength, vibratory strain, resonance and arm strength.

## Where to read more

The quick guides on the left take a few minutes each. Under **User guide and theory** you find the full user guide, the theory of both solvers with every equation, the validation record and the limits of the method. The same chapters are in the `docs` folder of the installation.

## Units

Everything is SI: metres, kilograms, newtons, seconds. Speeds are **equivalent airspeed** (EAS) in m/s unless marked otherwise. Thicknesses are shown in millimetres and moduli in GPa for convenience. CSV exports can be written in US customary units.

## Keyboard

| Key | Action |
| --- | --- |
| F5 | Run the envelope |
| Esc | Stop a running analysis |
| F6 | Next envelope-governing case |
| Ctrl+N / Ctrl+O / Ctrl+S | New, open, save |
| F1 | This guide |

> FlexLoads is a preliminary-design tool. Read **Limits of the method** before you rely on a number.
