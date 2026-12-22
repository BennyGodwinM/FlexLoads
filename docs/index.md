# FlexLoads documentation

FlexLoads is a Windows workbench for aeroelastic loads. It estimates the structural loads of a flexible aircraft over its whole flight envelope, checks the structure against them, and screens for flutter, divergence, control reversal and resonance. It covers fixed-wing aircraft and rotorcraft of any layout, from a single main rotor to a multirotor.

## Chapters

| Chapter | Read it for |
| --- | --- |
| [User guide](user-guide.md) | Installing, the workbench, building a model, reading results, exports, the command line |
| [Theory: fixed wing](theory-fixed-wing.md) | Vortex lattice, beam model, aeroelastic trim, internal loads, margins, divergence, reversal, flutter, V-n diagrams and gusts |
| [Theory: rotors and multirotors](theory-rotorcraft.md) | Rotating blade, blade-element and momentum aerodynamics, periodic response, trim, thrust allocation, blade strength, fan plot, arms |
| [Worked examples](examples.md) | Complete analyses of real vehicles from published data, with inputs, results and how to read them |
| [Validation](validation.md) | Every benchmark check, and a plain statement of what is verified and what is first-cut |
| [Limits of the method](limits.md) | What the model assumes and where it must not be used |

## In one paragraph

A fixed-wing project is a flexible cantilever wing (Euler-Bernoulli bending, St Venant torsion) coupled to a vortex lattice and trimmed by a balancing surface at every corner of the V-n diagram, for every mass case and altitude, plus the flight points of a mission. A rotorcraft project is an elastic rotating blade under blade-element air loads, marched around the azimuth to a periodic state and trimmed by speed or by collective and cyclic pitch, for a set of hover, forward-flight, manoeuvre, gust, control and failure cases. In both, the loads are enveloped, compared with allowables at ultimate load, and the conclusions listed as findings.

## Scope

FlexLoads is a preliminary-design tool. It is not a certification tool and its results must be independently verified before they support a safety-of-flight decision. The interfaces to AVIDES, ORION and ALDER write FlexLoads' own documented formats; their native formats are not implemented. See [Limits of the method](limits.md).

## License

FlexLoads is released under the MIT license.
