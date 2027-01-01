# How the load cases are built

A flight envelope is every combination of weight, altitude, speed and load factor the aircraft may legally reach. FlexLoads builds it from three inputs: **Design criteria**, **Mass cases** and the **Mission profile**.

## The V-n diagram

For each enabled mass case and each altitude station the program constructs a V-n diagram.

| Speed | Meaning | How it is set |
| --- | --- | --- |
| VS1 | 1 g stall speed | From CL max and the weight |
| VA | Design manoeuvring speed | Stall speed times the square root of the limit load factor |
| VB | Rough-air speed | Where the VB gust line meets the stall boundary |
| VC | Design cruise speed | Entered, cut back by MC at altitude |
| VD | Design dive speed | Entered, cut back by MD at altitude |

The limit manoeuvre load factors follow the selected certification basis. For Part 25 the positive limit is 2.1 + 24000 / (W + 10000) with W in pounds, kept between 2.5 and 3.8, and the negative limit is -1.0 up to VC, rising to 0 at VD.

## Cases per V-n diagram

| Group | Cases |
| --- | --- |
| Manoeuvre | Positive limit n at VA, VC and VD; negative limit n at VA, VC and VD |
| Level flight | 1 g at VC |
| Gust | Up and down gusts at VB, VC and VD |
| Roll | Two thirds of limit n with aileron up and down at VA, VC and VD |

The corner at VA and positive n is the positive high angle-of-attack case (PHAA); VD and positive n is the positive low angle-of-attack case (PLAA). They load the wing box differently, which is why both are kept.

## Gust loads

Gust cases use the Pratt discrete-gust formula. The load factor increment is proportional to the gust velocity, the speed and the lift-curve slope, and inversely proportional to the wing loading. FlexLoads uses the **flexible** lift-curve slope, so a wing that washes out under load also sees smaller gust increments.

The derived gust velocities (66, 50 and 25 ft/s at VB, VC and VD) reduce with altitude above 20000 ft.

## Dynamic gust response

Pratt's formula treats the aircraft as rigid. The dynamic gust response flies the same gust in time, at VB, VC and VD of every mass case and altitude, with the aircraft free to heave and the wing free to vibrate in its normal modes. The gust is a "1 - cosine" bump; its gradient distance is 12.5 mean chords unless you change it under Design criteria > Gusts.

The result stands next to the quasi-steady gust case. It does **not** add load cases: the envelope, the margins and the NASTRAN deck are still built from the quasi-steady cases. A finding tells you when the dynamic loads exceed the envelope. Switch the simulation off under Design criteria > Gusts if you do not need it.

Lift does not follow a gust at once. By default the simulation uses the lift build-up of a two-dimensional aerofoil. **Solver Settings > Lift build-up** switches to the published functions for a finite wing, chosen by aspect ratio. Run both if you want to see how much the assumption matters for your wing; on a transport wing the difference is a few per cent.

## Tuned gust lengths

Current transport rules (14 CFR 25.341 and CS 25.341) do not fix the length of the gust. They ask for gusts with gradient distances from 30 ft to 350 ft and for the length that gives the largest value of each load. Switch **Tuned gust lengths** on under Design criteria > Gusts to fly this family: twelve gusts at every gust speed, each with the design gust velocity the rule gives for its length and altitude.

Two ratios lower the gust velocity at low altitude: maximum landing weight and maximum zero-fuel weight, each divided by maximum take-off weight. Leave them at 1 if you do not know them; that gives the highest gust velocity.

Read the result with one caution. The aircraft in the simulation heaves but does not pitch. A real aircraft pitches into a long gust, which lowers the first peak and adds a rebound of the opposite sign once the gust has passed. Treat the loads of the longest gusts as uncertain. Like the dynamic gust response, the sweep adds no load cases and does not change the envelope or the margins.

## Mission cases

Each mission segment adds five flight-point cases at its own weight, fuel, Mach number and altitude: 1 g, design gust up and down, and limit manoeuvre up and down. They show the loads the aircraft actually meets along a flight, next to the corner cases of the design envelope.

## Stall-limited cases

A case whose peak section lift coefficient exceeds the section maximum cannot be flown steadily. It is solved and listed, but marked **stall-limited** and left out of the loads envelope and the margins.

## The envelope

After all cases are solved, the program records at every spanwise station the largest and smallest shear, bending and torque and the case that produced each. Those governing cases are the ones written to NASTRAN decks.

## Your own cases and switches

Each generated family (manoeuvre, gust, roll, mission) can be switched off under Design criteria. **User load cases** adds flight points of your own: mass case, altitude, speed, load factor, and optionally a gust and an aileron angle. They are analysed exactly as entered, next to the generated cases or instead of them.

## Rotorcraft cases

For every enabled mass case, altitude and group of equally loaded rotors:

| Group | Cases |
| --- | --- |
| Hover | 1 g, maximum and minimum load factor |
| Forward flight | Half and full maximum speed at 1 g; manoeuvres at maximum speed; the never-exceed speed when its factor is above 1 |
| Gust | Vertical gust up and down in hover and at maximum speed, with the controls frozen |
| Control | Trim thrust plus the control demand, for vehicles with more than one rotor |
| Overspeed | Hover at the overspeed factor (collective control), or a run at maximum drive speed (fixed pitch) |
| Rotor out | The largest share a surviving rotor carries, when switched on and a failure can be balanced |

How much each rotor carries follows from the rotor positions and the centre of gravity of the mass case. A demand beyond what the rotor can deliver is solved at the highest thrust it reaches and marked **rotor-limited**.
