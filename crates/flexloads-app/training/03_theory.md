# Theory in brief

This page explains the model for an engineer who knows beams and basic aerodynamics but has not done aeroelastic loads before.

## Why the wing's flexibility matters

Lift bends the wing up and twists it. Twist changes the local angle of attack, which changes the lift, which changes the twist again. The loads you want are the ones at the end of that loop, not the ones on a rigid wing.

- On an **aft-swept** wing, bending up rotates streamwise sections nose-down. The tip unloads, lift moves inboard, and root bending drops. The wing is also less effective, so it flies at a higher angle of attack.
- On a **straight** wing whose aerodynamic centre is ahead of the elastic axis, lift twists the wing nose-up. That adds lift, and above the **divergence** speed the structure can no longer hold it.
- An aileron's lift acts far aft and twists the wing against the aileron. Above the **reversal** speed the roll goes the wrong way.

## The structural model

The semi-wing is a cantilever beam along the swept elastic axis, with bending stiffness EI and torsional stiffness GJ that vary along the span. Each node has three degrees of freedom: deflection w, bending slope and twist.

Stiffness comes from one of three sources: a sized wing box (skins, spar webs, material), root and tip EI and GJ, or a station table imported from a structural tool.

The streamwise twist that the air sees combines beam twist and bending slope:

```
alpha = theta cos(sweep) - (dw/ds) sin(sweep)
```

The second term is the bend-twist coupling of a swept wing.

## The aerodynamic model

One horseshoe vortex per spanwise strip, bound at the quarter chord and controlled at the three-quarter chord (a Weissinger vortex lattice). Compressibility is included with the Prandtl-Glauert rule. A strip-theory option uses two-dimensional section lift for comparison with classical results.

The result is a matrix A that gives strip lift per unit dynamic pressure from the strip angles of attack.

## Coupling them

Structural flexibility gives the twist caused by unit strip loads, a matrix C. Putting the two together for dynamic pressure q:

```
(I - q C A) alpha_elastic = q C A alpha_rigid + (moment and inertia terms)
```

One linear solve gives the elastic twist. The matrix on the left becomes singular at the divergence dynamic pressure, which is how divergence is found.

## Trim

For every load case the program solves two balance equations at once: vertical force (lift plus tail load equals load factor times weight) and pitching moment about the centre of gravity. The unknowns are the root angle of attack and the balancing tail load.

## Internal loads

Shear, bending and torque at each station are the sum of everything outboard of it: air loads minus inertia loads of structure, fuel and point masses, all multiplied by the load factor. Fuel and engines on the wing therefore **relieve** bending, which is why zero-fuel cases are often critical.

## Margins of safety

For a wing box, the limit loads are multiplied by the ultimate factor (1.5) and converted to stresses: cover tension, cover compression (limited by skin buckling between stringers if enabled) and spar-web shear, with a compression-shear interaction.

```
MS = allowable / applied - 1
```

A negative margin means the structure does not carry ultimate load.

## Flutter

Flutter is a self-excited oscillation in which two modes (typically bending and torsion) exchange energy with the airflow. FlexLoads computes the wing's normal modes, adds unsteady strip aerodynamics based on the Theodorsen function, and solves for each mode's frequency and damping as speed increases (the p-k method). The speed at which damping crosses zero is the flutter speed.

Regulations require flutter, divergence and reversal to lie above 1.15 times the dive speed VD. The Stability page shows all three against that line.
