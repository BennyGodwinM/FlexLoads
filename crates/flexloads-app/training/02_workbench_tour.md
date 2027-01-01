# Workbench tour

The window follows the layout of mainstream CAE pre- and post-processors: commands on top, the model on the left, properties on the right, documents in the middle, diagnostics at the bottom.

## Ribbon

The tabs follow the order of the work.

| Tab | What it holds |
| --- | --- |
| Home | Project files, Run, the findings and the report: everything for a routine run |
| Model | One button per part of the aircraft and of the flight envelope definition |
| Analysis | Run and Stop, solver settings, model check, validation suite |
| Results | One button per result page, and navigation between governing cases |
| Interfaces | Tool connectors, exports, station-table import |
| View | 3D orientation, deformation scale, contour quantity, light and dark theme |
| Learn | Guides, guided tutorials, validation |

Buttons that need results are greyed out until a run has finished.

## Model Browser (left)

A tree of everything that defines the analysis. Selecting an item shows its editor in the Properties panel. After a run, a **Results** branch appears with shortcuts to every result page.

## Properties (right)

Editors for the selected item. Drag a number sideways to change it, or double-click to type. Every label has a tooltip that explains the quantity and why it matters.

Editing anything marks the results **out of date**: the status bar says so, and the 3D View returns to the undeformed shape until you run again.

Under the editor, the **Selected load case** card summarises the case all result pages are showing.

## Document tabs (centre)

| Page | Use it to |
| --- | --- |
| 3D View | See the deformed wing and a result contour. Drag to rotate, right-drag to pan, wheel to zoom, double-click to fit. Hover the wing to probe a station |
| V-n Diagram | Check the manoeuvre and gust envelope and where the solved cases sit on it. Click a marker to select that case |
| Spanwise Loads | Read lift, shear, bending, torque, section CL and deflection of the selected case against the envelope |
| Loads Envelope | See the maximum and minimum loads and the bending-torque interaction plot at any station |
| Stability | Read flutter (V-g and V-f), aileron effectiveness and the boundaries over altitude |
| Gust Response | Follow the aircraft through the design gust with the wing free to vibrate, and compare the loads with the quasi-steady gust case and the envelope. With tuned gust lengths switched on, see which gust length is the worst; with pitch freedom, see the aircraft pitch |
| Margins | Find where and why the lowest margin of safety occurs |
| Mission | Follow loads along the mission profile |

## Bottom panel

- **Messages** logs what the program did.
- **Findings** lists issues by severity. Click one to go to its case.
- **Load Cases** is a sortable, filterable table of every case. Type words into the filter (for example `gust vc`) and click a column header to sort. The selected row drives all result pages.

## Status bar

Shows the current activity, progress of a running analysis, whether the results are current, and the key wing dimensions.
