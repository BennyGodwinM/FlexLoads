# Reading the results

## Start with the findings

Findings are sorted by severity. Each one names the governing case and the number behind it.

| Category | What triggers it |
| --- | --- |
| Strength | A margin of safety below zero (error) or below +0.10 (warning) |
| Deformation | Tip deflection above 10 % of the semi-span (information), above 15 % (warning) |
| Flutter, Divergence, Aileron reversal | The speed lies below the required multiple of VD (error) or within 10 % of it (warning) |
| Gust response | The dynamic gust loads, or those of the tuned gust lengths, exceed the largest load of the quasi-steady cases by more than 2 % (a warning, or information when those loads are part of the envelope); the largest ratio of dynamic to quasi-steady root bending, the worst gust length, and with pitch freedom the neutral point, static margin and short period used (information) |
| Envelope | Cases that are stall-limited or above the compressibility limit |
| Aerodynamics | Flexibility changes the lift-curve slope by more than 15 % |

Click a finding to select its case and open the page that explains it.

## Signs

| Quantity | Positive means |
| --- | --- |
| Shear | Net upward load outboard of the station |
| Bending moment | Tip bent upward (upper cover in compression) |
| Torque | Nose-up twisting moment about the elastic axis |
| Deflection | Upward |
| Twist | Nose-up, measured streamwise |

All loads are **limit** loads for **one** semi-wing. Margins are evaluated at ultimate load.

## The spanwise page

The dashed lines are the envelope over all cases, so you can see at a glance whether the selected case governs anywhere. The section-CL plot shows how close each station is to stall; on a swept flexible wing the peak moves inboard as the tip washes out.

## The interaction plot

A single station must carry bending and torque at the same time. The bending-torque plot shows every case as a point; the convex hull around them is the design envelope for that section. Cases on the hull are labelled. A case that is not the maximum in either bending or torque can still lie on the hull and govern a combined check.

## The stability page

- **V-g**: each curve is one mode. Damping below zero is stable. Flutter is the first crossing to positive damping.
- **V-f**: flutter usually occurs where two frequencies approach each other.
- **Aileron effectiveness** falls from 1 at low speed; reversal is where it reaches zero.
- **Boundaries over altitude** puts flutter, divergence and reversal against VD and the required margin, in equivalent airspeed.

## The gust response page

Choose a flight point at the top. Everything on the page is an **increment about 1 g flight**.

- **Gust velocity** is the bump the aircraft flies through. With pitch freedom this plot shows the gust as an angle (gust velocity over flight speed) and the pitch angle of the aircraft beside it: watch the nose go down as the gust passes.
- **Load factor increment** is the acceleration of the fuselage. The dashed line is Pratt's value.
- **Root bending increment** rings after the gust has passed: that is the first bending mode. The dashed line is the quasi-steady gust case.
- **Shear, bending and torque along the span** show 1 g flight, 1 g plus and minus the quasi-steady gust, 1 g plus and minus the dynamic gust, and the static envelope, which here is always that of the quasi-steady cases. Where the dynamic curve lies outside it, those cases do not cover the gust.

The ratio of dynamic to quasi-steady root bending is the dynamic factor. It is largest when the time to cross the gust is close to the period of the first bending mode, which usually means high true airspeed at altitude.

With **Tuned gust lengths** switched on the page has two more plots and one more curve:

- **Root bending by gust length** and **Load factor by gust length** show the peak of each of the twelve gusts against its gradient distance. The red point is the largest. A peak in the middle of the range is a gust tuned to the wing; a curve still rising at 107 m means the longest gust governs. Switch on pitch freedom before you trust that: it matters most for the long gusts.
- The green curves in the spanwise plots are 1 g plus and minus the largest increment of all twelve gusts.

The time histories on the page are still those of the single design gust.

## What to do about a problem

| Finding | Typical remedies |
| --- | --- |
| Skin buckling | Reduce the stringer pitch, thicken the skin |
| Cover tension or compression | Thicken the skin, deepen the box, change material |
| Spar-web shear | Thicken the webs |
| Flutter | Raise torsional stiffness (skin thickness), move mass forward of the elastic axis |
| Divergence | Raise torsional stiffness, move the elastic axis forward, add aft sweep |
| Aileron reversal | Raise torsional stiffness, move the aileron inboard |
| Dynamic gust beyond the envelope | Size the affected stations for the dynamic value. The margins shown do not include it unless you switch on Gust loads in the envelope under Design criteria > Gusts. A stiffer wing in bending moves the first mode away from the gust |
| Tuned gust beyond the envelope | As above. Torque inboard of an engine mounted ahead of the wing is a common case: the quasi-steady gust case lets the weight of the engine relieve the torque at the moment of peak lift, and on a vibrating wing the two do not coincide. Size the inner wing for the dynamic torque |
| Large deflection | Raise bending stiffness; treat linear results with caution |

Change the value in the Properties panel and press F5. A run takes less than a second, so iterating is cheap.

## Rotorcraft results

| Page | Read it for |
| --- | --- |
| Rotor Performance | Whether the rotor is sized for the vehicle: thrust, power and figure of merit against thrust and speed |
| Blade Loads | The bending envelope along the blade, strain and margin, and the root moment around the azimuth |
| Fan Plot | Blade frequencies against rotor speed; a crossing with a harmonic ray is a resonance |
| Airframe | Hub loads of every case, the rotor each case loads, arm stress, margin and frequency |

| Finding | Typical remedies |
| --- | --- |
| Low blade margin | Thicker or stiffer root section, lower load factor, more blades to share the thrust |
| Vibratory strain above the endurance limit | Stiffen the root, reduce the maximum speed, move a blade frequency away from a harmonic |
| Blade resonance at the operating speed | Change stiffness or mass distribution, or the operating speed |
| Rotor-limited cases | More blade area, speed or diameter; or accept that the load factor cannot be reached |
| Disc stalled | Lower the blade loading: more chord, more blades or more speed |
| Low arm margin | Larger tube diameter or wall, shorter arm |
| Arm resonance | Stiffer tube or lighter motor, to move the arm frequency out of the 1/rev and blade-passing ranges |
