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

## Mission cases

Each mission segment adds five flight-point cases at its own weight, fuel, Mach number and altitude: 1 g, design gust up and down, and limit manoeuvre up and down. They show the loads the aircraft actually meets along a flight, next to the corner cases of the design envelope.

## Stall-limited cases

A case whose peak section lift coefficient exceeds the section maximum cannot be flown steadily. It is solved and listed, but marked **stall-limited** and left out of the loads envelope and the margins.

## The envelope

After all cases are solved, the program records at every spanwise station the largest and smallest shear, bending and torque and the case that produced each. Those governing cases are the ones written to NASTRAN decks.
