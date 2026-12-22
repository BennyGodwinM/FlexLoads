# Worked examples

Three complete analyses of real vehicles: a regional turboprop, a light helicopter and a heavy camera hexacopter. Each one is built from figures the manufacturer or a research report has published, run through the whole envelope, and read the way you would read your own project.

> These are independent engineering models. They are not manufacturer data, they are not approved by anyone, and their results say nothing about the airworthiness of the real vehicles.

## 1. How to read these examples

Published data describes the outside of a vehicle: span, area, weights, speeds, rotor radius. It almost never describes the inside: skin gauges, blade stiffness, tube sizes. Every input below therefore carries one of three labels.

| Label | Meaning |
| --- | --- |
| **P** | Published figure, found in the sources listed at the end |
| **D** | Derived from published figures by a stated calculation |
| **E** | Estimate. A reasonable value for this class of vehicle, not a fact about this one |

A result is only as good as the weakest input behind it. Loads (bending moments, thrust, power) depend mostly on **P** and **D** inputs and are the dependable part. Margins of safety, flutter speeds and resonance warnings depend on the **E** inputs and describe the model structure, not the real one.

A few figures are marked **P?**. They are widely quoted, and I am confident of them, but the search for a primary source did not confirm them for this guide. Check them before relying on them.

### Opening an example

- In the workbench: Home > New, then pick one of the three entries that start with "Worked example". Press F5 to run it.
- From the command line, `flexloads-cli examples <folder>` writes all templates and examples as project files, and `flexloads-cli run <file> --out <folder> --report` runs one and writes the loads and an HTML report.
- The installer puts the same project files in the `examples` folder.

All results below come from version 1.0.0 with the default solver settings. Run the examples yourself and you will get the same numbers.

## 2. Regional turboprop: ATR 72-600 class wing

A 70-seat twin turboprop with a straight, high aspect ratio wing. It sits squarely inside what the method is good at: subsonic, unswept, a cantilever wing with engines on it.

### Inputs

| Input | Value | Label |
| --- | --- | --- |
| Wing span | 27.05 m | P |
| Wing area | 61.0 m2 (aspect ratio 12.0) | P |
| Fuselage length | 27.17 m | P |
| Maximum take-off mass | 23,000 kg | P |
| Maximum zero-fuel mass | 21,000 kg | P |
| Maximum fuel | 5,000 kg | P |
| VMO / MMO | 250 kt / Mach 0.55 | P? |
| Maximum operating altitude | 25,000 ft (7,620 m) | P? |
| Limit load factors | +2.5 / -1.0 (transport category rule) | D |
| Planform | Constant 2.57 m chord to 4.83 m from the centre line, then tapering to 1.59 m at the tip | D |
| Outer-panel sweep, twist | 3 degrees of quarter-chord sweep, 3 degrees of washout | E |
| Design dive speed | 300 kt / Mach 0.62 (1.2 x VMO) | E |
| Wing box | Two-spar aluminium box over 45 % of the chord, 18 % thick at the root and 13 % at the tip | E |
| Cover thickness | 11.0 mm at the root to 1.6 mm at the tip, skin and stringers smeared together | E, sized |
| Engine, propeller and nacelle | 1,000 kg on each wing, 4.05 m from the centre line, 2.0 m ahead of the elastic axis | E |
| Fuel tanks | 30 % to 80 % of the semi-span | E |
| Tail arm and area | 13.5 m, 11.7 m2 | E |
| Landing mass, light mass, centres of gravity | 22,350 kg, 14,500 kg, 16 % to 28 % MAC | E |

The planform is marked **D** because the chords and the break position were chosen to reproduce the published area exactly; a three-view drawing would give slightly different numbers. The real aircraft's outer wing box is reported to be carbon fibre. The model uses an aluminium box throughout.

The cover thickness is marked "sized". The first guess of 4.2 mm gave a margin of -0.70, which is the program telling you the wing is far too light. The thickness was raised until the lowest margin was a little above zero. That is the normal way to use a loads tool early in a design, and it is the "Fix a negative margin" tutorial applied to a whole wing.

### What the run produces

Five mass cases, four altitudes and the standard manoeuvre, gust, roll and mission cases give **410 load cases**, solved in about 0.3 seconds, plus 20 flutter and divergence sweeps.

| Result | Value |
| --- | --- |
| Largest root bending moment (limit) | +1,370 kN m, case 200: gust at VC, zero-fuel mass, 5,080 m, n = 2.76 |
| Largest negative root bending moment | -592 kN m |
| Root bending in 1 g cruise at VC, maximum payload | 449 kN m |
| Lowest margin of safety | +0.12, cover compression at the root, case 200 |
| Largest tip deflection | 1.27 m, 9.4 % of the semi-span |
| First wing modes | 2.28 Hz, 6.75 Hz, 10.33 Hz |
| Flutter | 244 m/s EAS at 7.1 Hz, 1.59 x VD |
| Divergence | 533 m/s EAS, 3.45 x VD |
| Aileron reversal | 363 m/s EAS, 2.35 x VD; 87 % effective at VD |
| Stall-limited cases | 6 of 410 |

### How to read it

- **The critical case is a gust, at zero fuel.** For a light wing loading and a high aspect ratio, a 15 m/s gust at cruise speed gives a larger load factor (2.76) than the 2.5 g manoeuvre. The zero-fuel mass is critical because fuel in the wing bends it down and relieves the root; with empty tanks that relief is gone. In the gust at VB the root margin is +0.15 at zero-fuel mass and +0.52 with full tanks at the same total lift. This is why a zero-fuel mass limit exists.
- **The engines relieve the root too.** Each 1,000 kg installation, 4 m out, takes about 110 kN m off the root moment at 2.76 g.
- **Margins grow outboard.** Root +0.12, mid-span about +1.1, outer wing above +1.5. A linear taper of thickness cannot follow a bending moment that falls roughly with the cube of the distance from the tip, and a minimum gauge takes over outboard. A real wing is sized panel by panel; in FlexLoads you would switch the structure to station properties for that.
- **Flutter is comfortably clear, and it should be.** A straight wing with the engines ahead of the elastic axis is a benign layout. The number rests on estimated stiffness and on strip aerodynamics, so treat it as an indication.
- **Six cases are stall-limited.** The V-n corner asks for more lift than CL max gives at low speed and high altitude. They stay in the table, marked, and are left out of the envelope.

### What this example does not tell you

It does not tell you the margins of the real wing: the structure is an estimate sized by the program. It has no landing, ground, propeller or engine-out cases. The loads on the propeller plane and the nacelle are outside the model.

## 3. Light helicopter: Bo 105 class main rotor

The Bo 105 main rotor is the classic hingeless rotor and one of the best documented: four glass-fibre blades bolted to a rigid titanium hub, with no flap or lag hinges. Flapping happens by bending the blade root, so the root carries large moments. That makes it a good test of a blade loads method.

### Inputs

| Input | Value | Label |
| --- | --- | --- |
| Rotor radius | 4.91 m | P |
| Blades, chord | 4, constant 0.27 m (solidity 0.070) | P |
| Twist | -8 degrees, linear | P |
| Tip speed | 218 m/s | P |
| Rotor speed | 424 rpm | D |
| Hub | Hingeless | P |
| Blade Lock number | 5.0 | P |
| First flap frequency | 1.12 per rev | P |
| Maximum take-off mass, empty mass | 2,500 kg, 1,276 kg | P |
| Never-exceed speed | 145 kt | P |
| Limit load factors | +3.5 / -1.0 | P |
| Blade mass | 5.59 kg/m, uniform | D |
| Flap stiffness EI | 13,200 N m2, uniform | D |
| Blade clamp radius | 8 % of the radius (0.39 m) | E |
| Pre-cone | 2.5 degrees | E |
| Section lift limit | CL max 1.2 | E |
| Maximum level speed | 131 kt | E |
| Design gust | 9.1 m/s (30 ft/s, the small-rotorcraft rule) | D |
| Fuselage drag area | 1.4 m2 | E |
| Axial stiffness EA | 1.2e8 N at the root to 0.8e8 N at the tip | E |
| Allowable strain | 10,000 microstrain ultimate, 3,000 alternating | E |
| Light mass | 1,600 kg | E |

Two inputs are calibrated instead of guessed, which is the standard way to pin down a blade whose lay-up you do not know:

- **Mass from the Lock number.** The Lock number is the ratio of aerodynamic to inertial flap moments, `gamma = rho a c R^4 / I_b`. With the published 5.0 it gives the blade's flap inertia, and a uniform blade with that inertia weighs 5.59 kg/m.
- **Stiffness from the flap frequency.** The stiffness was adjusted until the model's first flap mode sat at the published 1.12 per rev at full rotor speed.

A unit test in the build keeps both calibrations: it fails if the example's Lock number leaves 5.0 or its first flap frequency leaves 1.12 per rev.

### What the run produces

Two mass cases and two altitudes give **52 load cases** in about one second.

| Result | Value |
| --- | --- |
| Flap modes at 424 rpm | 1.12, 2.92, 5.50 and 9.02 per rev |
| Hover at 2,500 kg, sea level | Collective 14.1 degrees, 390 kW, figure of merit 0.72, coning 3.0 degrees |
| Level flight at 131 kt | 422 kW, advance ratio 0.31, tip Mach 0.84 |
| Level flight at 145 kt | 522 kW, 10 % of the disc stalled |
| Root flap bending in hover, 1 g | 146 N m |
| Largest root flap bending | 4,160 N m, case 7: -1 g at 131 kt |
| Lowest blade margin | +0.07 at the root, case 7 |
| Largest load factor reached in hover | 2.43 g at 2,500 kg, 3.5 g at 1,600 kg |
| Rotor-limited cases | 12 of 52 |

### How to read it

- **Pre-cone does what it is for.** The hub holds the blades tilted up by 2.5 degrees. In 1 g hover the blades cone to 3.0 degrees, so they sit almost on their unloaded line and the root moment is only 146 N m. Set the pre-cone to zero in the blade panel and run again: the hover root moment rises to about 1,970 N m, thirteen times as much, and the pull-up margin goes negative. The hingeless rotor only works because of this detail.
- **The critical case is negative g.** At -1 g the blades are pushed down while the pre-cone holds them up, so the two effects add. That is why case 7 governs and not the pull-up.
- **3.5 g is a structural limit, not a promise.** At maximum mass the rotor reaches 2.43 g in hover before the blades run out of lift; at 131 kt it reaches 1.34 g, because the retreating blade stalls first. At 1,600 kg it does reach 3.5 g. FlexLoads solves such cases at the thrust the rotor can actually produce and marks them rotor-limited. These are the hardest the blades can be loaded in that condition, so they belong in the loads envelope.
- **Altitude takes speed away.** At 3,000 m and maximum mass, 131 kt level flight is itself rotor-limited: 29 % of the disc is at CL max. Real helicopters lower their never-exceed speed with altitude for this reason.
- **The second flap mode sits at 2.92 per rev,** close to the 3 per rev harmonic, and the program warns about it. On a four-bladed rotor the 3 per rev blade loads feed vibration into the airframe. Whether the real blade sits there is beyond a uniform model to say.
- **The fatigue warning needs judgement.** The largest alternating strain (4,400 microstrain) comes from the gust case at 131 kt and 3,000 m with over half the disc stalled. That is a rare transient, not a condition the rotor dwells in. In steady flight at 131 kt the alternating strain is about 980 microstrain, a third of the assumed endurance limit.

### What this example does not tell you

Only flap bending is modelled. A hingeless rotor's lag and torsion loads, its air and ground resonance, and its stall flutter are outside the method. The root of the real blade is a tailored flexure, not a uniform beam, so the strain at the root is indicative only. The second and higher flap frequencies are predictions; the published values were not available to compare. The tail rotor is not modelled.

## 4. Heavy hexacopter: Matrice 600 Pro class

A six-rotor camera platform with fixed-pitch folding propellers on carbon arms, controlled by rotor speed.

### Inputs

| Input | Value | Label |
| --- | --- | --- |
| Diagonal wheelbase | 1,133 mm (rotors on a 0.567 m circle) | P |
| Mass with batteries, no payload | 9.5 kg | P |
| Maximum take-off mass | 15.5 kg | P |
| Propeller | 2170 type: 21 inch diameter, 7 inch pitch | D |
| Maximum speed | 65 km/h in still air | P |
| Service ceiling with these propellers | 2,500 m | P |
| Maximum wind | 8 m/s | P |
| Effective pitch ratio | 0.46 | E |
| Blade chord | 46 mm at the root to 20 mm at the tip | E |
| Blade material | Carbon-reinforced moulding, E = 40 GPa | E |
| Highest rotor speed | 5,200 rpm | E |
| Arm tube | 40 mm diameter, 2 mm wall, carbon | E |
| Motor, propeller and controller mass | 0.50 kg at each arm tip | E |
| Load factors, vertical gust | 2.0 / 0.3, 5 m/s | E |
| Drag area | 0.12 m2 | E |

The propeller size is marked **D** because it is read from the type number, which by the usual convention gives diameter and pitch. Nominal pitch is measured on the flat lower face of the blade; a cambered section still lifts at that angle, so the model uses an effective pitch about 3 degrees higher. The published 8 m/s is a steady wind the vehicle can hold position in. It is not a vertical gust, so the gust is an estimate.

### What the run produces

Two mass cases and two altitudes give **61 load cases**.

| Result | Value |
| --- | --- |
| Hover at 15.5 kg | 3,940 rpm, 25.3 N and 242 W per rotor, 1,450 W in all |
| Hover at 9.5 kg | 3,100 rpm, 116 W per rotor, 700 W in all |
| Highest static thrust | 45 N per rotor at 5,200 rpm, 1.77 x the hover thrust at maximum mass |
| One rotor out, 15.5 kg | Hardest-working rotor at 5,060 rpm, 42 N |
| Blade flap modes at 3,000 rpm | 2.47 and 7.57 per rev |
| Lowest blade margin | +2.4 |
| Arm, first bending frequency | 72 Hz |
| Lowest arm margin | +43 |
| Rotor-limited cases | 5 of 61 |

### How to read it

- **Strength is not the problem; stiffness and resonance are.** Blade and arm margins are large. That is typical of small multirotors, whose parts are sized by handling, crashes and vibration and not by flight loads.
- **The arm warning is the finding to act on.** With the assumed tube the arm bends at 72 Hz. Hover at maximum mass is 3,940 rpm, which is 66 Hz once per revolution: 8 % below the arm frequency, and the speed range in flight crosses it. Any propeller imbalance shakes the arm at once per revolution, so this is the frequency to keep away from. Open Model > Arms, raise the tube diameter and watch the frequency move. Stiffness rises with the cube of the diameter.
- **Power margin sets the envelope.** At maximum mass the rotors reach 1.77 g before the drive runs out of speed, so the 2 g case is rotor-limited. At 2,500 m the air is thinner and the limit drops to 1.38 g.
- **Losing a rotor is survivable in thrust.** With rotor 2 stopped the remaining five can still balance weight, roll and pitch at 15.5 kg, with the hardest-working rotor at 97 % of its top speed. The balance does not include yaw; read the case as a load condition.
- **Payload costs endurance quickly.** Hover takes 1,450 W of shaft power at 15.5 kg and 700 W at 9.5 kg. Power rises with mass to the power 1.5, so the last kilograms of payload are the expensive ones.
- **Blade resonance crossings are listed, not all alarming.** A fixed-pitch rotor changes speed all the time, so its blade frequencies cross rotor harmonics somewhere in the range. The one worth a look is the first flap mode crossing 2 per rev at 4,140 rpm, just above the hover speed at maximum mass.

### What this example does not tell you

Folding propeller hinges, motor and controller limits, battery sag, frame flexibility other than the arms, and the flight controller are all outside the model. Climb and descent are not separate cases.

## 5. Walkthrough video

A walkthrough of the three examples being opened and run in the workbench, with a caption on every step: [flexloads-examples.mp4](media/flexloads-examples.mp4) (2 minutes 40 seconds, no sound). It is in the `docs/media` folder of the project and of an installation. For each example it shows the model, the run, and the result pages discussed above.

The video is made by the program itself. `FlexLoads.exe --walkthrough <folder>` replays the steps and saves one frame per step, and `tools/make-video.ps1` joins the frames with the encoder that ships with Windows. After a change to the program the video can be made again from the same script, so it cannot fall out of date.

## 6. Sources

Figures marked **P** were checked against these sources when this guide was written. Several sources agree on most figures, so they are listed by vehicle and not figure by figure.

ATR 72-600:

- ATR, "ATR 72-600" fact sheet and marketing booklet: [atr-aircraft.com](https://www.atr-aircraft.com/our-aircraft/atr-72-600/)
- EASA type certificate data sheet EASA.A.084, ATR 42 and ATR 72: [easa.europa.eu](https://www.easa.europa.eu/en/document-library/type-certificates/aircraft-cs-25-cs-22-cs-23-cs-vla-cs-lsa/easaa084-atr-42atr-72)

Bo 105 rotor:

- R. L. Peterson and others, full-scale hingeless rotor wind-tunnel test, American Helicopter Society, 1994: [rotorcraft.arc.nasa.gov](https://rotorcraft.arc.nasa.gov/Publications/files/Peterson_1994_AHS.pdf)
- NASA technical reports on the hingeless rotor (radius, chord, twist): [ntrs.nasa.gov](https://ntrs.nasa.gov/api/citations/19770020161/downloads/19770020161.pdf)
- European Rotorcraft Forum papers on the Bo 105 rotor (flap and lag frequency ratios): [dspace-erf.nlr.nl](https://dspace-erf.nlr.nl/)
- Type specifications (masses, never-exceed speed, load factors): [en.wikipedia.org](https://en.wikipedia.org/wiki/MBB_Bo_105)

Matrice 600 Pro:

- DJI, Matrice 600 Pro specifications: [dji.com](https://www.dji.com/support/product/matrice600-pro)

Product and company names belong to their owners and are used here only to say which published data a model is based on.
