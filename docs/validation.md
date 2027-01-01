# Validation

Every numerical building block of FlexLoads is checked against a closed-form result or a published benchmark. The same 51 checks run in three places: Analysis > Validation Suite in the workbench, `flexloads-cli selftest` on the command line, and as an automated test when the program is built. A release is not made unless all of them pass.

This chapter lists what is checked, to what accuracy, and, just as important, what is not.

## 1. How to read a check

Each check has a reference value, the computed value, the difference in percent and a tolerance. The tolerance is tight where the reference is exact and the method should reproduce it, and wider where the reference itself is an approximation of a different kind (for example a lifting-line formula compared with a vortex lattice).

## 2. Numerical kernels

| Check | Reference | Typical error |
| --- | --- | --- |
| Theodorsen function, real and imaginary parts at k = 0.2 and 1.0 | Tables of NACA Report 496 | below 0.03 % |
| Complex eigenvalue solver | A companion matrix with known roots | exact to rounding |

## 3. Fixed-wing structure

| Check | Reference | Typical error |
| --- | --- | --- |
| Cantilever tip deflection under a tip load | `P L^3 / (3 E I)` | exact to rounding |
| Cantilever tip twist under a tip torque | `T L / (G J)` | exact to rounding |
| First and second bending frequency of a uniform cantilever | `(1.875)^2 sqrt(EI / (m L^4))` and `(4.694)^2 ...` | below 0.001 % |
| First torsion frequency of a uniform cantilever | `(pi / 2L) sqrt(GJ / I_alpha)` | 0.01 % |
| First two coupled modes of the Goland wing | Published modal data, 7.66 and 15.24 Hz | 0.05 % |
| Mass of the Goland semi-wing | Mass per length times length | exact |

## 4. Fixed-wing aerodynamics

| Check | Reference | Typical error |
| --- | --- | --- |
| Lift-curve slope of a rectangular wing of aspect ratio 6 | 4.45 per radian, between lifting-line (4.52) and lifting-surface (4.3 to 4.4) values | -5 % |
| Lift-curve slope at aspect ratio 400 | Thin-aerofoil limit `2 pi AR / (AR + 2)` | -0.3 % |
| Ratio of lift-curve slope at Mach 0.6 to Mach 0 | Prandtl-Glauert through the Helmbold equation | -0.3 % |

The reference at aspect ratio 6 is a value between the lifting-line and lifting-surface results. The single-row lattice gives 4.22, a few percent below the lifting-surface range, so lift-curve slopes of low-aspect-ratio wings are slightly under-predicted. The tolerance of 6 % is set to accept this known property of the method, not to hide it.

## 5. Fixed-wing aeroelasticity

| Check | Reference | Typical error |
| --- | --- | --- |
| Divergence speed of the Goland wing | Closed form `q_D = (pi / 2L)^2 GJ / (c e a0)` | 0.02 % |
| Flutter speed of the Goland wing | 137.2 m/s, Goland and Luke (1948), exact strip theory | -0.2 % |
| Flutter frequency of the Goland wing | 70.7 rad/s, same source | -1.0 % |
| Trim: wing lift plus tail load equals load factor times weight | Equilibrium | exact to rounding |
| Root shear equals lift minus inertia of the semi-wing | Equilibrium | exact to rounding |
| An aft-swept wing has a lower flexible than rigid lift-curve slope | Sign of the bend-twist coupling | pass or fail |
| Gust factor of the rigid aircraft in the gust simulation, at mass ratios 15, 40 and 120 | Pratt and Walker's `0.88 mu / (5.3 + mu)`, itself a curve fit | -1.4, -0.8 and -0.5 % |
| Wing lift at the end of a long sharp-edged gust on an aircraft too heavy to move | Static aeroelastic solution of the same wing | -0.05 % |
| Flexible aircraft in a sharp-edged gust: fuselage rise, mid-wing and outer-wing deflection after 0.18 s | Example aircraft of Houbolt, NACA Report 1010 (1951), figure 9; values measured on the scanned figure, good to about 2 % | +2.1, +1.1 and +2.3 % |
| The same aircraft: wing bending moment at the inboard station after 0.16 s | The same report, station loads of figure 10 | -2.3 % |
| Tuned gust: reference gust velocity at 30 000 ft, flight profile factor at sea level, design gust velocity for a 30 ft gradient | The formulas of 14 CFR 25.341(a)(4) to (6), worked by hand | 0.00 % each |

### The Goland wing

The Goland wing is the standard flutter benchmark: a uniform, unswept cantilever 6.096 m long with a 1.829 m chord, elastic axis at 33 % chord and section centre of gravity at 43 %. With two-dimensional incompressible unsteady aerodynamics its exact flutter speed is 137.2 m/s at 70.7 rad/s. Home > New > Goland wing loads it so that the V-g plot can be inspected directly.

The flexible-aircraft check reproduces the example of NACA Report 1010: six concentrated weights on the semi-span, bending stiffness and chord given at six stations, a rigid fuselage, no torsion, 210 mph, a sharp-edged gust of 10 ft/s. The report solved it with a recurrence in time steps of 0.01 s on six lumped stations; FlexLoads solves it with its own beam model, six wing modes and its state-space gust simulation. To compare like with like the check uses the lift functions of the report (a one-term Wagner function for aspect ratio 6 and a two-term Kussner function, both counted in root semi-chords) in place of the two-dimensional functions the analysis uses. With its default functions FlexLoads gives 17 % more outer-wing deflection and 18 % more peak bending in this sharp-edged gust; with Jones' finite-wing functions for this aspect ratio, 15 % and 14 % more. About half of the 18 % comes from counting the lag in each strip's own chord instead of the centre-line chord, and most of the rest from the Wagner function. The report paired the Wagner function of an aspect-ratio-6 wing with the Kussner function of a two-dimensional aerofoil, so its gust lift builds up slowly while its relieving lift builds up fast. The check therefore verifies the structural dynamics and the time integration with the report's own aerodynamics. It does not say which lift functions are right; the limits chapter discusses that choice.

The reference values were measured on the report's figures, scanned at 300 dots per inch. The 26 deflection values above 0.5 in (six stations, 0.10 to 0.18 s) all agree within 2.9 %. The bending moment at the inboard station agrees within 3 % from 0.12 s on and at its peak; at 0.10 s, while the load is still building, FlexLoads is 9 % higher.

The three tuned-gust checks show that the program applies the gust velocities of the rule as written. They say nothing about the response to those gusts, which rests on the checks of the gust simulation above.

## 6. Rotor structure

| Check | Reference | Typical error |
| --- | --- | --- |
| First and second flap frequency of a rotating uniform cantilever at non-dimensional speeds 0, 4 and 12 | Wright and others (1982) | below 0.001 % |
| Centrifugal tension at the root of a uniform blade | `m Omega^2 R^2 / 2` | exact |
| Flap frequency of a hinged rigid blade with 5 % hinge offset | `sqrt(1 + 3 e / (2 (1 - e)))` = 1.0387 per rev | exact to rounding |

## 7. Rotor aerodynamics and trim

| Check | Reference | Typical error |
| --- | --- | --- |
| Hover thrust of a reference rotor | Blade-element momentum theory by independent quadrature | 0.4 % |
| Hover induced power | Thrust times inflow, same quadrature | 0.3 % |
| Hover power exceeds the ideal momentum power | Figure of merit below 1 | pass or fail |
| Flap moment at the hinge of an articulated blade vanishes | Air, inertia and centrifugal moments balance | 0.04 % of the air-load moment |
| Root moment of a stiff pre-coned blade spinning without air load | Integral of `m Omega^2 r beta_p (r - r0)` along the blade | -0.08 % |
| Glauert inflow at twice the hover induced speed | Closed-form root, 0.48587 of the hover value | exact to rounding |
| Quadcopter in hover: four times the rotor thrust equals the weight | Equilibrium after speed trim | 0.007 % |
| Helicopter at maximum speed: rotor thrust equals the trim demand | Equilibrium after collective and cyclic trim | 0.002 % |
| Helicopter at maximum speed: tip path levelled by cyclic | First-harmonic flapping removed | pass or fail |

## 8. Thrust allocation and planform

These are unit tests of the build, not part of the 51. They include three for the worked examples: the turboprop reproduces the published wing area, the helicopter blade reproduces the published Lock number and first flap frequency, and the hexacopter layout has the published wheelbase.

| Check | Expected |
| --- | --- |
| Symmetric layouts share thrust equally | Equal shares for quad, hexa, octo |
| A tandem follows the lever rule | 0.625 and 0.375 for the test geometry |
| A single rotor away from the centre of gravity | Reported as not balanceable |
| A quadcopter with one rotor out | Opposite rotor unloaded, adjacent pair at half each |
| An irregular layout | Roll and pitch moments about the centre of gravity vanish |
| A station table that describes a trapezoid | Same area, mean chord and local geometry as the trapezoid |
| A cranked planform | Area and mean aerodynamic chord equal to hand integration |

## 9. What has been verified, and what has not

The honest status of each part of the program:

| Part | Status |
| --- | --- |
| Beam elements, modes, eigen-solvers, Theodorsen function | Verified against exact results |
| Vortex lattice, compressibility correction | Verified against classical values for simple planforms |
| Divergence and flutter | Verified on the Goland wing with strip theory. Not verified against a swept or tapered flutter benchmark, nor against flight or tunnel data |
| Static aeroelastic trim and loads | Equilibrium verified exactly. The load distribution of a flexible swept wing has not been compared with a higher-order code or with test |
| V-n diagrams and gust formula | Implemented from the published formulas; checked by inspection, no independent benchmark |
| Dynamic gust response | Rigid aircraft verified against Pratt's gust factor and against an independent convolution solution of the same equation; the slow limit verified against the static solution. Flexible aircraft verified against one published solution: the unswept two-engine transport of NACA Report 1010 in a sharp-edged gust, deflections within 3 % and peak wing bending within 3 %, which is about the accuracy of reading the report's figures. That case has no torsion and no sweep, so the coupling of bending and twist in a gust is not covered by it, and nothing has been compared with flight data. The tuned gust lengths use the same simulation; their gust velocities are checked against the rule's formulas. Pitch freedom: the rigid aircraft in heave and pitch agrees within 1 % with an independent Runge-Kutta solution of the classical two equations (wing, balancing surface with downwash and its lag, fuselage moment), and the neutral point reported is where the pitch stiffness of the simulation changes sign. Both are automated tests outside the suite. The pitch model has not been compared with another program or with flight, and its inputs are estimates unless the neutral point is entered |
| Margins of safety | Textbook formulas; no comparison with a detailed stress analysis |
| Rotating blade modes | Verified against exact results |
| Hover thrust and power | Verified against an independent evaluation of the same theory. Not compared with measured rotor performance |
| Forward-flight blade loads, vibratory loads, hub moment | First-cut. Trim and equilibrium are verified; the load magnitudes have not been compared with a comprehensive rotor code or with flight-test data |
| Rotor-limited cases, thrust allocation, rotor-out case | Logic verified by unit tests; engineering judgement, not validated against test |
| Arm loads and frequency | Closed-form beam formulas |
| AVIDES, ORION and ALDER connectors | Not verified: no specification was available |
| Update check | Logic tested; not exercised against a real public release |

Use the validated parts with confidence inside their stated range, and treat the first-cut parts as engineering estimates to be confirmed before they carry a decision.

## 10. Running the suite

In the workbench, Analysis > Validation Suite runs the checks and lists them with reference, computed value and error. On the command line:

```
flexloads-cli selftest
```

It prints the same table and returns exit code 0 only if every check passes.
