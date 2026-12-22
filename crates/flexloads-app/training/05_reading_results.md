# Reading the results

## Start with the findings

Findings are sorted by severity. Each one names the governing case and the number behind it.

| Category | What triggers it |
| --- | --- |
| Strength | A margin of safety below zero (error) or below +0.10 (warning) |
| Deformation | Tip deflection above 10 % of the semi-span (information), above 15 % (warning) |
| Flutter, Divergence, Aileron reversal | The speed lies below the required multiple of VD (error) or within 10 % of it (warning) |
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

## What to do about a problem

| Finding | Typical remedies |
| --- | --- |
| Skin buckling | Reduce the stringer pitch, thicken the skin |
| Cover tension or compression | Thicken the skin, deepen the box, change material |
| Spar-web shear | Thicken the webs |
| Flutter | Raise torsional stiffness (skin thickness), move mass forward of the elastic axis |
| Divergence | Raise torsional stiffness, move the elastic axis forward, add aft sweep |
| Aileron reversal | Raise torsional stiffness, move the aileron inboard |
| Large deflection | Raise bending stiffness; treat linear results with caution |

Change the value in the Properties panel and press F5. A run takes less than a second, so iterating is cheap.
