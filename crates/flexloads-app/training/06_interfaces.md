# Interfaces to other tools

FlexLoads exchanges data through files. Three documented formats cover the common needs, and **connector profiles** direct one of them to the exchange folder of a particular tool.

## AVIDES, ORION and ALDER

> No public file specification was available for AVIDES, ORION or ALDER when this version was written, so their native formats are **not** implemented and nothing here has been tested against those tools.

Their connector profiles are pre-configured to write FlexLoads' documented formats. To connect one for real:

1. Find out which format the tool can read (many loads and sizing tools accept CSV tables or NASTRAN bulk data).
2. Open Interfaces > Manage and set the profile's format, units and exchange folder.
3. Export, import on the other side, and compare a few numbers against the FlexLoads report.
4. Tick **Format verified** in the profile. The warning disappears.

If a tool needs its own layout, the neutral JSON file is complete and self-describing, so a small conversion script is the usual route. Send a sample file of the target format and a native writer can be added.

## Neutral JSON

Schema name `flexloads.loads/1`. One file with:

- the project and its reference geometry,
- the spanwise stations,
- every load case: flight condition, trim, and shear, bending, torque, deflection, twist and margin per station,
- the loads envelope with the governing case per station,
- V-n data, stability results, the dynamic gust response and findings.

## CSV tables

| File | Content |
| --- | --- |
| cases.csv | One row per load case: condition, trim and root loads |
| spanwise_loads.csv | Shear, bending, torque, deflection, twist and margin per case and station |
| strip_airloads.csv | Lift and section CL per case and strip |
| loads_envelope.csv | Maximum and minimum loads per station with governing cases |
| aeroelastic_stability.csv | Flutter, divergence and reversal per mass case and altitude |
| gust_response.csv | Dynamic gust response per flight point: load factor and root load increments next to the quasi-steady values, and with pitch freedom the neutral point, static margin and short period |
| gust_response_stations.csv | The same per station: 1 g, quasi-steady increment and dynamic increment of shear, bending and torque, and the largest increment of the tuned gust lengths when they are switched on |
| gust_tuned.csv | Tuned gust lengths: one row per gust length and flight point with the design gust velocity, the peak load factor and root load increments, and which loads peak at that length |
| issues.csv | The findings |

## NASTRAN bulk data

A stick model of the semi-wing: GRID points on the elastic axis, CBAR elements with PBAR and MAT1 properties, CONM2 masses, and one SUBCASE per envelope-governing case. Each subcase combines the aerodynamic FORCE and MOMENT cards with a GRAV card for the load factor through a LOAD card. Fields are 8 characters wide.

Check the deck in your pre-processor before use: card conventions differ between NASTRAN versions. Dynamic gust cases (DYN and TUN) are not in the deck, because they hold peak loads that need not occur together; a comment at the top says how many were left out. Their loads are in the CSV and JSON files.

## Station-table import

Interfaces > Station Table reads stiffness and mass from a structural tool. The CSV needs a header row and these columns, in SI units:

```
eta, EI, GJ, mass_per_length [, cg_frac, rg_frac, mb_allow, t_allow]
```

`eta` is the spanwise position from 0 (root) to 1 (tip).

## Launching a tool

A profile can name an executable and arguments. After the export FlexLoads starts it, replacing `{file}` with the main exported file and `{dir}` with the exchange folder.

## Command line

`flexloads-cli.exe` runs without the workbench, for batch work and scripting:

```
flexloads-cli run project.flexloads.json --out results --format all --report
flexloads-cli run project.flexloads.json --out exchange --connector ORION
flexloads-cli selftest
```

The exit code is 0 on success and 3 when the findings contain an error.
