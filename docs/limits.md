# Limits of the method

FlexLoads is built for conceptual and preliminary design: fast, physically sound loads to size a wing, a blade or a frame and to find aeroelastic problems early. This chapter says plainly where it stops.

## 1. What it is good for

- Sizing loads for wing-box, blade and frame trade studies.
- Seeing how sweep, stiffness, fuel, engine placement, rotor speed and layout move loads and margins.
- Early screening for flutter, divergence, aileron reversal and blade or arm resonance.
- Producing a consistent loads set for a downstream finite-element model.
- Teaching: every result can be traced to an equation in the theory chapters.

## 2. What it must not be used for

- Certification loads, flutter clearance or any showing of compliance.
- Final structural sizing.
- Any safety-of-flight decision without independent verification.

## 3. Fixed wing: what the model assumes

- **Linear aerodynamics.** Attached, inviscid, subsonic flow. No shocks, no separation, no stall model beyond flagging cases beyond CL max.
- **Compressibility by the Prandtl-Glauert rule**, frozen at the Mach cap in the solver settings (0.85 by default). Transonic loads need CFD or wind-tunnel data.
- **One chordwise row of vortices.** Spanwise loading is resolved; chordwise pressure distribution is not.
- **Linear structure.** Small deflections and a straight Euler-Bernoulli beam along the mean elastic axis. Results above roughly 10 to 15 % tip deflection are indicative only; the findings flag this. A cranked load path is represented by its mean sweep.
- **A cantilevered semi-wing.** The fuselage is rigid and the root is clamped. Free-free modes, fuselage flexibility, engine-pylon modes and whole-aircraft dynamics are not represented.
- **One planar lifting wing.** No second wing, strut, joined wing, winglet or significant dihedral.
- **Quasi-steady manoeuvres.** No time-domain manoeuvre simulation, no landing, taxi or ground loads.
- **Discrete gusts only.** Gusts are solved quasi-steadily by Pratt's formula, and dynamically with heave and the wing modes: one 1 - cosine gust, and on request the family of gust lengths of 14 CFR / CS 25.341(a). There is no continuous turbulence. The load envelope and the margins of safety use the quasi-steady gust cases only, unless the dynamic gust loads are added to them on request.
- **Pitch in a gust is an estimate.** Pitch freedom is an option of the gust response. It matters for the long gusts of the tuned family. On the regional transport template at 5 500 m and 150 m/s EAS, pitch lowers the first peak of the root bending by 2 % for a 44 m gust gradient and by 11 % for the 107 m (350 ft) one, and the rebound of the opposite sign grows from a third of the peak to about the size of the peak for the long gust. With the neutral point entered at 45 % MAC in place of the estimated 66 %, the first peak of the long gust is unchanged and the rebound is 63 % of it. So the result depends on the stability of the aircraft. The program estimates it from the wing, a balancing surface with the downwash of an elliptic wing, and Munk's moment of a spheroid for the fuselage, which leaves out the wing's upwash on the nose and the nacelles; the pitch inertia comes from a radius of gyration. Check the neutral point and the short period in the findings against the aircraft's stability data and enter the neutral point if you have it. The stick is fixed: no pilot, autopilot or load alleviation. The fuselage is rigid, the balancing surface is rigid and quasi-steady, and its own loads are not reported. The pitch model has been checked against an independent solution of the same two equations, not against another program or flight.
- **Dynamic gust cases are envelopes.** When the dynamic gust loads are added to the envelope, each case holds the largest shear, bending and torque at every station together, although they need not occur at the same instant. That is on the safe side for the margins and can be well on the safe side where torque and bending peak at different times. These cases are not balanced load sets and are left out of the NASTRAN export.
- **Lift build-up in the gust response.** By default the Wagner and Kussner functions of a two-dimensional aerofoil are applied to the three-dimensional steady lift, counted in each strip's own chord. Solver settings offers R. T. Jones' functions for a finite wing instead, interpolated by aspect ratio. Those were derived for elliptic wings, and neither choice has been compared with a measured gust response. On a finite wing the gust lift builds up faster and so does the relieving lift of the wing's own motion, and the two changes largely cancel: on the aspect-ratio-10 transport of NACA Report 1010 the finite-wing functions give a peak wing bending 3 % below the default in a sharp-edged gust and 1 % below it in a 1 - cosine gust of 12.5 chords. That report paired a finite-wing Wagner function with a two-dimensional Kussner function, a combination that gives 15 % less than the default in the sharp-edged gust and 8 % less in the 1 - cosine gust.
- **Strip unsteady aerodynamics for flutter**, incompressible and without tip-loss correction. This matches the classical benchmarks and is usually conservative for high aspect ratios; it is not a substitute for a doublet-lattice flutter analysis, and it does not find control-surface, T-tail or body-freedom flutter.
- **The balancing surface is a point force** in the load cases, and a rigid quasi-steady surface in the pitch freedom of the gust response. Tail, canard, fuselage and control-surface loads are not produced. Canard downwash on the wing is ignored. A tailless aircraft is not trimmed in pitch.
- **Simplified strength checks** of an idealised two-cover box: cover tension, compression, skin buckling and web shear. No fatigue, damage tolerance, joints, cut-outs, pressure or local effects.

## 4. Rotorcraft: what the model assumes

- **Flap bending only.** No lead-lag motion, no blade torsion, no pitch-link loads, and none of the couplings between them. Chordwise bending and torsional loads are absent.
- **Blade-element aerodynamics with a linear lift curve**, capped at CL max. No dynamic stall, no stall flutter, no unsteady aerodynamics beyond the blade's own motion.
- **Momentum inflow.** Annular momentum theory in axial flight; uniform inflow with a linear gradient in forward flight. No free or prescribed wake, so no blade-vortex interaction. Vortex-ring state and steep descent are not modelled.
- **Advance ratio.** Forward-flight loads are most credible between about 0.1 and 0.35. Above 0.4 the reverse-flow region and the linear inflow limit the accuracy; the findings flag this.
- **Compressibility** by Prandtl-Glauert, capped at Mach 0.85. No drag rise or shock effects; advancing-tip Mach numbers above 0.9 are flagged.
- **Isolated rotors.** Each rotor is solved alone. Tandem overlap, coaxial interaction, multirotor wake interference, fuselage download and ground effect are not computed.
- **One blade design per vehicle.** All rotors share blade, speed and control type. A tail rotor, a pusher propeller or rotors of different size cannot be part of the same project.
- **Isolated-rotor trim.** Thrust is prescribed and the tip-path plane is held level. There is no free-flight trim of the whole aircraft, no fuselage attitude and no control mixing.
- **Thrust allocation** balances thrust, roll and pitch about the centre of gravity. Yaw is not balanced. The rotor-out case is a load condition, not a controllability analysis.
- **Rigid hub, shaft and drive.** No ground or air resonance, no drive-train dynamics, no teetering-hub kinematics.
- **Arms are clamped tubes with a tip mass.** Plate frames, folding joints, landing gear and landing loads need their own analysis.
- **No wing-rotor coupling.** A tiltrotor or a lift-plus-cruise vehicle can be studied as a wing project and a rotor project, but not in transition as one aircraft.

## 5. What has been validated

The validation chapter lists every check and gives the status of each part of the program. In short: the structural and numerical kernels, classical aerodynamics, Goland-wing divergence and flutter, rotating-blade modes and hover performance are verified against exact or published results. Forward-flight rotor loads, the gust and manoeuvre case logic and the strength checks are first-cut engineering methods that have not been compared with flight or test data. The dynamic gust response is verified for the rigid aircraft against Pratt's gust factor, for a slow gust against the static solution, and for a flexible aircraft against the published solution of NACA Report 1010 (an unswept wing in bending only). A swept wing that twists in the gust has not been compared with another dynamic loads code, and nothing has been compared with flight data.

## 6. Tool interfaces

The AVIDES, ORION and ALDER connectors write FlexLoads' own documented formats. Their native formats are not implemented and nothing has been tested against those tools, because no public specification was available. See the user guide, section 10.

## 7. Software

- Installers and executables are not code-signed. Windows may show a SmartScreen prompt on first run.
- The update check reads public GitHub releases without signing in. It cannot see releases of a private repository.
- Results are deterministic for a given project file and program version; they may change between versions as methods improve, and the release notes say when they do.
