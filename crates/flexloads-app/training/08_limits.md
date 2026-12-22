# Limits of the method

FlexLoads is built for conceptual and preliminary design: quick, physically sound loads to size a wing and to spot aeroelastic problems early. Know where it stops.

## What the model assumes

- **Linear aerodynamics.** Attached, inviscid, subsonic flow. No shocks, no separation, no stall modelling beyond flagging cases that exceed the section CL max.
- **Compressibility by the Prandtl-Glauert rule**, frozen at the Mach limit in the solver settings (0.85 by default). Transonic loads need CFD or wind-tunnel data.
- **Linear structure.** Small deflections, a straight beam along the elastic axis, no geometric stiffening. Results above roughly 10 to 15 % tip deflection are indicative only; the findings flag this.
- **A cantilevered semi-wing.** The fuselage is rigid and the root is clamped. Free-free modes, fuselage flexibility and whole-aircraft dynamics are not represented.
- **Quasi-steady manoeuvres and discrete gusts.** No time-domain manoeuvre simulation, no continuous turbulence, no dynamic gust response, no landing or ground loads.
- **Strip unsteady aerodynamics for flutter**, without tip-loss or compressibility corrections. This matches the classical benchmarks and is usually conservative for high aspect ratios; it is not a substitute for a doublet-lattice flutter analysis.
- **The tail** only balances pitching moment. Tail, fuselage and control-surface loads are not produced.
- **Simplified strength checks** of an idealised two-cover box: cover tension, compression, skin buckling and web shear. No fatigue, damage tolerance, joints, cut-outs or local effects.

## What it is good for

- Sizing loads for wing-box trade studies.
- Seeing how sweep, stiffness, fuel and engine placement move loads and margins.
- Early flutter, divergence and reversal screening.
- Producing a consistent loads set for a downstream finite-element model.

## What it must not be used for

- Certification loads or flutter clearance.
- Final structural sizing or any safety-of-flight decision without independent verification.

## Tool interfaces

The AVIDES, ORION and ALDER connectors write FlexLoads' own documented formats. Their native formats are not implemented; see **Interfaces to other tools**.
