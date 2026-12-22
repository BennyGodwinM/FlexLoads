# Validation

Every release is checked against closed-form results and published benchmarks. The same checks run from Analysis > Validation Suite, from `flexloads-cli selftest`, and as an automated test in the build.

## What is checked

| Area | Benchmark |
| --- | --- |
| Unsteady aerodynamics | Theodorsen function against the tabulated values of NACA Report 496 |
| Eigenvalue solver | A matrix with known real and complex eigenvalues |
| Beam elements | Tip deflection and tip twist of a cantilever against beam theory |
| Normal modes | First and second bending and first torsion frequency of a uniform cantilever |
| Coupled modes | The first two modes of the Goland wing against published values |
| Vortex lattice | Lift-curve slope of a rectangular wing of aspect ratio 6, the two-dimensional limit, and the compressibility correction |
| Divergence | The Goland wing against the closed-form divergence speed |
| Flutter | Flutter speed and frequency of the Goland wing (Goland and Luke, 1948) |
| Trim and loads | Force equilibrium of a trimmed case and the root shear of the free semi-wing |
| Aeroelastic trend | An aft-swept wing has a lower flexible than rigid lift-curve slope |

## The Goland wing

The Goland wing is the standard flutter benchmark: a uniform, straight cantilever wing 6.096 m long with a 1.829 m chord. Its exact flutter speed with two-dimensional unsteady aerodynamics is 137.2 m/s at 70.7 rad/s. FlexLoads reproduces the speed within 0.2 % and the frequency within 1 %.

Home > New > Goland wing loads it, so you can inspect the V-g plot yourself.

## Reading the table

Each row shows the reference value, the computed value, the difference in percent and the tolerance that defines a pass. Tolerances are wide where the reference itself is approximate (the lift-curve slope of a finite wing differs between lifting-line and lifting-surface theory) and tight where it is exact.

Press **Run validation suite** below to execute the checks now.
