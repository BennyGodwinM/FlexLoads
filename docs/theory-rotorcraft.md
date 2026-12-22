# Theory: rotors and multirotors

This chapter states the equations of the rotor solver in the order the program applies them: the rotating blade, the air loads, the periodic response, trim, load recovery, strength, and the airframe arms. One model serves a helicopter main rotor, a tandem, a coaxial pair and a multirotor of any number of rotors; what differs between them is the control type and the layout, both of which are inputs.

## 1. Scope

One blade is analysed as an elastic beam in flap (out-of-plane) bending, rotating at constant speed, under blade-element air loads. All blades of a rotor are identical and all rotors of a vehicle share one blade design, one nominal speed and one control type.

| Item | Convention |
| --- | --- |
| r, x | Radius along the blade; x = r / R |
| psi | Azimuth, zero over the tail, increasing in the direction of rotation; psi = 90 deg is the advancing side |
| Omega | Rotor speed, rad/s |
| w | Flap deflection of the blade, positive in the thrust direction |
| Layout axes | x aft, y right, from the vehicle reference point |

What is not in the model is listed in section 16 and in the limits chapter. The most important: no lead-lag or torsion motion, no free wake, no dynamic stall, no interference between rotors.

## 2. Blade geometry and section properties

Chord varies linearly from the root cut-out to the tip. Blade pitch is either a linear twist between root and tip angles, or, when a pitch ratio is given, the constant geometric pitch of a propeller:

```
theta_tw(r) = atan( P / (2 pi r) )        P = (pitch ratio) * 2 R
```

Section properties come from one of two sources.

**Solid section.** A solid aerofoil of one material with thickness t = (thickness ratio) c. For typical aerofoil shapes

```
A  = 0.685 c t              section area
I  = 0.036 c t^3            flap second moment of area
m  = rho_mat A,   EI = E I,   EA = E A
z  = t / 2                  extreme-fibre distance
```

This suits moulded propellers and solid composite or wooden blades.

**Direct.** Mass per length, flap stiffness EI and axial stiffness EA given at root and tip and interpolated. Use this for built-up blades with a spar, where the section constants above do not apply.

## 3. The rotating blade

### Centrifugal tension

A blade element at radius r is pulled outward by everything outboard of it:

```
T(r) = Omega^2 * integral from r to R of ( m rho ) d rho
```

This tension is what makes a rotor blade so much stiffer in flight than at rest. It adds a geometric stiffness proportional to Omega squared.

### Finite elements

The blade from the cut-out to the tip is divided into equal elements (20 by default, 6 to 60) with two degrees of freedom per node, deflection w and slope w'. Each element has the Euler-Bernoulli bending stiffness, a consistent mass matrix and a geometric stiffness integrated with four Gauss points:

```
K = K_E + Omega^2 K_G

K_G,ij = integral over the element of  T1(r) N_i'(r) N_j'(r) dr
```

where T1 is the tension at unit rotor speed and N' are the derivatives of the cubic shape functions. Because K_G is computed once at unit speed, the stiffness at any rotor speed is a single scaled addition, which is what makes the fan plot and the speed trim cheap.

| Hub | Root condition |
| --- | --- |
| Hingeless | Deflection and slope fixed at the cut-out: the root carries bending moment |
| Articulated | Deflection fixed, slope free: a flap hinge at the cut-out, no root moment |

A teetering rotor is not modelled as such; an articulated blade is the closest representation of its loads.

### Modes

The flap modes solve `K phi = omega^2 M phi` at the rotor speed of the case. Four modes are kept by default (1 to 8). They are mass-normalised, so each mode behaves as a unit-mass oscillator.

The validation suite checks the first two rotating frequencies of a uniform cantilever against the published values of Wright and others at three rotor speeds, and the hinged rigid blade against the closed form `omega / Omega = sqrt(1 + 3 e / (2 (1 - e)))` for hinge offset e.

### Pre-cone

Many hubs, hingeless ones above all, hold the unloaded blade tilted up out of the hub plane by a small angle `beta_p`. Flap deflection `w` is then measured from that tilted line. The centrifugal force on a blade element acts in the hub plane, so on the tilted blade it has a component across the blade axis, pulling it back toward the plane:

```
p_c(r) = - m(r) Omega^2 r beta_p        [N/m, in the flap direction]
```

This load is added to the air load when the modes are forced and when the bending moments are summed (sections 7 and 8). It is not a hub force: the blade tension carries an equal and opposite vertical component into the hub, so thrust is unchanged. In forward flight the tilt also adds `v_x beta_p cos(psi)` to the flow through the blade, exactly as blade slope does.

The purpose of pre-cone is to cancel the steady flap bending at the design thrust. A blade whose lift would cone it to `beta_p` on a hinge sits on its unloaded line and carries almost no root moment. Away from that thrust, and most of all at negative load factor, the moment returns. The coning angle the program reports is `beta_p` plus the elastic coning.

## 4. The flow at the disc

A load case gives the gross mass, the load factor n, the flight speed V, the altitude and the share s of the total thrust this rotor carries. Airframe drag tilts the thrust vector forward:

```
D     = 1/2 rho V^2 f                    f = equivalent flat-plate drag area
tilt  = atan( D / max(|n W|, 0.1 W) )
T_tot = sign(n) sqrt( (n W)^2 + D^2 )
T     = s T_tot                          thrust demanded from this rotor
v_x   = V cos(tilt)                      flow in the disc plane
v_z   = V sin(tilt)                      flow through the disc
```

The advance ratio is `mu = v_x / (Omega R)`. Density and speed of sound come from the standard atmosphere at the case altitude.

## 5. Section air loads

At radius r and azimuth psi the blade section sees the velocities

```
U_T = Omega r + v_x sin(psi)                          in the disc plane, normal to the blade
U_P = v_z + v_i + w' + v_x (dw/dr) cos(psi)           through the disc
```

where v_i is the induced velocity (section 6), w' the flap velocity and dw/dr the local blade slope. The last term is the component of the forward speed that the coned and flapped blade sees along its own normal. The inflow angle and angle of attack are

```
phi   = atan2( U_P, U_T )
alpha = theta_0 + theta_1c cos(psi) + theta_1s sin(psi) + theta_tw(r) - phi
```

with theta_0 the collective and theta_1c, theta_1s the cyclic pitch (all zero for a fixed-pitch rotor). The section coefficients are

```
cl = a0 alpha / sqrt(1 - M^2)          M = sqrt(U_T^2 + U_P^2) / a, capped at 0.85
     limited to +/- cl_max
cd = cd0 + cd2 alpha^2                 alpha limited to +/- 0.6 rad in this term
```

A section at its cl limit is counted as stalled. Lift does not drop after stall; it stays at cl_max. The forces per unit span, normal to and in the disc plane, are

```
dL = 1/2 rho U^2 c cl F_tip        dD = 1/2 rho U^2 c cd
f_z = dL cos(phi) - dD sin(phi)    flap direction (thrust)
f_x = dL sin(phi) + dD cos(phi)    in-plane (torque, H-force)
```

Where U_T is zero or negative (the reverse-flow region on the retreating side at high advance ratio) the section is treated as unloaded.

## 6. Induced velocity

Two inflow models are used, switched on the advance ratio.

### Axial flight and hover (mu below 0.03)

Blade-element momentum theory equates, for each annulus, the thrust from momentum theory with the thrust from the blade elements. With the local solidity `sigma = N c / (pi R)`, the climb inflow ratio `lambda_c = v_z / (Omega R)` and Prandtl's tip-loss factor F:

```
p      = sigma a / (16 F) - lambda_c / 2
lambda = sqrt( p^2 + sigma a theta x / (8 F) ) - p
v_i    = lambda Omega R - v_z

F      = (2 / pi) acos( exp( -(N / 2) (1 - x) / (x phi) ) ),     phi = lambda / x
```

a is the section slope with its compressibility correction. F and lambda are iterated together. The result is a radial distribution of induced velocity with the correct tip roll-off, which is what a thrust and power estimate needs.

Sections with negative lift are solved as the mirror-image problem and the sign restored, so a blade whose inboard part pushes down while the tip lifts is handled consistently.

### Forward flight (mu of 0.03 and above)

The mean induced velocity follows Glauert's momentum formula, solved by fixed-point iteration:

```
v_i0 = T / ( 2 rho A sqrt( v_x^2 + (v_z + v_i0)^2 ) )
```

It reduces to the hover value `sqrt(T / (2 rho A))` at zero speed and to the wing-like `T / (2 rho A V)` at high speed. Across the disc the inflow varies linearly (Drees):

```
v_i(x, psi) = v_i0 ( 1 + k_x x cos(psi) + k_y x sin(psi) )

k_x = (4/3) (1 - cos(chi) - 1.8 mu^2) / sin(chi)
k_y = -2 mu
chi = atan( v_x / |v_z + v_i0| )            wake skew angle
```

The fore-aft gradient k_x loads the rear of the disc more than the front and is the main source of the lateral flapping and of the vibratory loads at low speed. Tip loss in forward flight uses an effective radius:

```
B = 1 - sqrt(2 C_T) / N          kept between 0.85 and 1
```

with lift faded to zero outboard of B R. The mean inflow is updated once per revolution from the thrust of that revolution, under-relaxed by 0.6.

The switch between the two models at mu = 0.03 leaves a small step in the predicted power; it is visible in the speed sweep and has no effect on the load cases, which sit either at hover or well above the switch.

## 7. Periodic response

With mass-normalised modes phi_j and modal coordinates q_j, `w(r, t) = sum( phi_j(r) q_j(t) )`, each mode obeys

```
q_j'' + 2 zeta omega_j q_j' + omega_j^2 q_j = Q_j(t)
Q_j = integral over the blade of  f_z(r, t) phi_j(r) dr
```

zeta is the structural damping ratio. The aerodynamic damping, which is large in flap, is inside f_z through the w' term of U_P.

The equations are marched around the azimuth (72 steps per revolution by default, 24 to 360). Each step uses the exact solution of the oscillator for constant forcing, in a predictor-corrector pair: predict with the air loads at the start of the step, re-evaluate them at the predicted end state, and correct with the average. A mode fast enough to swing through more than about a sixth of a cycle in one step cannot be resolved that way; it is taken to respond statically, `q_j = Q_j / omega_j^2`, which is accurate precisely because it is far above the forcing.

Marching continues until the response repeats: thrust within 0.002 % and first-harmonic tip flapping within 0.01 % of the radius from one revolution to the next, to a maximum of 24 revolutions. One further revolution is then recorded.

## 8. Loads recovery

Section bending moments come from force summation, not from differentiating mode shapes, so they converge with few modes. At station r_k, summing over everything outboard:

```
M(r_k) = sum[ (f_z - m w'') dr (r - r_k) ]  -  sum[ m Omega^2 r dr ( w(r) - w(r_k) ) ]
```

The first sum is the moment of the net flap force (air load minus flap inertia). The second is the centrifugal relief: the tension acts on the deflected blade and bends it back. On an articulated blade the two cancel at the hinge; the validation suite checks that they do.

Over the recorded revolution the program keeps the maximum and minimum moment at every station, and from the root:

| Quantity | Definition |
| --- | --- |
| Thrust | N times the mean root shear |
| Torque, power | N times the mean of `integral( f_x r dr )`; power = torque times Omega |
| H-force | N times the mean of the in-plane force resolved aft |
| Hub moment | N/2 times the first-harmonic amplitude of the root moment plus shear times cut-out radius |
| Vibratory thrust | N times the N-per-rev amplitude of the root shear |
| Coning | From the mean tip deflection |

For identical blades only harmonics that are multiples of the blade number pass to the fixed frame as vibration, and the first harmonic of the root moment becomes a steady hub moment: that is the basis of the last three rows.

Derived performance numbers:

```
C_T / sigma     = T / (rho A (Omega R)^2) / sigma          blade loading
figure of merit = T^1.5 / sqrt(2 rho A) / P                hover only
tip Mach        = (Omega R + v_x) / a                      advancing tip
```

## 9. Trim

### Fixed pitch, speed controlled

Thrust varies nearly with speed squared, so the speed is updated as

```
Omega_new = Omega sqrt( T_target / T )
```

between 5 % and 100 % of the maximum drive speed, with a full periodic solution and new rotating modes at each step, until the thrust is within 0.02 %. A fixed-pitch rotor cannot push, so a demand below 5 % of its hover share is held at that floor.

### Collective and cyclic, constant speed

Three controls are found by Newton iteration to satisfy three conditions:

| Control | Condition |
| --- | --- |
| Collective theta_0 | Thrust equals the demand |
| Cyclic theta_1c | No first-harmonic cosine flapping at the tip |
| Cyclic theta_1s | No first-harmonic sine flapping at the tip |

The second and third hold the tip-path plane level to the shaft, which is the condition of zero steady hub moment. The Jacobian is formed by finite differences and refreshed every second iteration; steps are limited to 0.06 rad, collective to the range -15 to +35.5 deg and cyclic to plus or minus 20 deg. In hover only the collective is solved.

This is an isolated-rotor trim to a prescribed thrust and a level disc. It is not a free-flight trim of the whole aircraft: fuselage attitude, tail rotor and control mixing are not solved.

## 10. The lifting limit and rotor-limited cases

A trim is not accepted as flyable when the thrust misses the demand by more than 3 %, or when more than 30 % of the blade-station samples over the revolution are at cl_max. The second test matters because raising the pitch can still meet a thrust on paper with a third of the disc stalled, a state no real rotor sustains.

When a case demands more than the rotor can deliver, the program does not discard it. It finds the hardest condition the rotor can actually reach and uses that:

- **Collective control**: bisection on the thrust, seven steps, for the highest thrust that still trims within the limit above.
- **Fixed pitch**: the state at maximum drive speed.

The case is marked **rotor-limited**, the load factor it reached is reported next to the one asked for, and it stays in the loads envelope, because it is the heaviest loading the blades see in that condition. A case that cannot be brought to any acceptable state is marked not achievable and excluded.

## 11. Gusts

A vertical gust arrives faster than the pilot or controller reacts. The gust case therefore keeps the controls of the trimmed case (speed, collective and cyclic) and changes the flow through the disc by the gust velocity:

```
v_z,gust = v_z - w_gust          (w_gust positive upward)
```

The periodic response is then recomputed. An up-gust raises the angle of attack over the whole disc; the thrust and flapping that result are outputs of the case.

## 12. Sharing thrust between rotors

How much of the total thrust each rotor carries follows from the layout and the centre of gravity of the mass case, not from a vehicle type. The shares s_i must satisfy

```
sum( s_i )               = 1        total thrust
sum( s_i (y_i - y_cg) )  = 0        roll balance
sum( s_i (x_i - x_cg) )  = 0        pitch balance
```

With more than three rotors there are infinitely many solutions; the program takes the one of least norm, `min sum( s_i^2 )`, which is the most even distribution and the one a well-tuned mixer approaches. It is computed by orthogonalising the three conditions, so layouts in which the conditions are dependent are handled without special cases:

| Layout | Result |
| --- | --- |
| Single rotor at the centre of gravity | Share 1 |
| Single rotor away from the centre of gravity | Share 1, reported: thrust alone cannot balance the moment |
| Tandem | The lever rule: the rotor nearer the centre of gravity carries more |
| Symmetric quad, hexa, octo | Equal shares |
| Any asymmetric set of three or more | Least-norm solution with zero roll and pitch moment |

Yaw is balanced by torque reaction and is not part of this allocation. A share that comes out negative means the centre of gravity lies outside the region the rotors can balance while all lifting; it is reported as a finding.

Rotors with the same share and arm length see the same loads and are solved once as a group.

**One rotor inoperative.** For each rotor in turn the same least-norm problem is solved without it. Failures that the remaining rotors cannot balance with positive thrust are skipped; of the others, the largest surviving share defines the case. On a quadcopter, for example, losing one rotor leaves the opposite rotor at zero and the adjacent pair at half the weight each. Because yaw is not balanced, the case is a load condition, not a demonstration of controllability.

## 13. Blade strength

Flap bending and centrifugal tension combine into the extreme-fibre strain:

```
eps     = |M| z / EI  +  Omega^2 T1(r) / EA
MS      = eps_allow / ( UF eps ) - 1
```

|M| is the larger of the maximum and minimum moment over the revolution, UF the ultimate factor (1.5 by default) and eps_allow the ultimate allowable strain. Strain is used rather than stress because it is the natural allowable for composite blades.

The alternating part drives fatigue:

```
eps_alt = 1/2 ( M_max - M_min ) z / EI
```

It is compared with the endurance allowable (the alternating strain sustainable indefinitely). A blade in forward flight cycles once per revolution or faster, so a rotor at 400 rpm accumulates ten million cycles in about four hundred hours; the alternating strain usually matters more than the static margin.

## 14. Resonance: the fan plot

Blade frequencies are computed from zero to 120 % of the highest operating speed and plotted against rotor speed together with the harmonic rays 1/rev, 2/rev, and so on. A crossing is a speed at which a rotor harmonic forces a blade mode at resonance.

- **Fixed-pitch rotors** sweep a wide speed range, so crossings inside the operating range are listed, and one within 5 % of the hover speed at a harmonic up to the blade number is raised as a warning.
- **Constant-speed rotors** are checked at the nominal speed: a flap mode within 0.1/rev of an integer harmonic is raised. The first flap mode of an articulated or soft hingeless blade always sits just above 1/rev and is heavily damped by the air; it is exempt.

## 15. Airframe arms

When the rotors are carried on arms, each arm is a cantilevered tube from the centre body to the rotor, with the motor at its tip. For a case with rotor thrust T, torque Q, in-plane force H, hub moment M_h and load factor n:

```
F_tip   = T - n g m_motor
M_vert  = F_tip l - n g m_arm l / 2            bending from thrust and inertia
M_v     = |M_vert| + |M_h|
M_i     = |Q| + |H| l                          in-plane bending
T_tors  = |M_h|

sigma   = sqrt( M_v^2 + M_i^2 ) r_o / I
tau     = T_tors r_o / (2 I)
sigma_e = sqrt( sigma^2 + 3 tau^2 )            von Mises
MS      = F_allow / ( UF sigma_e ) - 1
```

The direction of the hub moment and in-plane force relative to the arm changes with heading, so each is applied where it is most severe. The first bending frequency of the arm, with the motor mass at the tip and 23.6 % of the tube mass added to it, is

```
f = (1 / (2 pi)) sqrt( 3 E I / ( (m_motor + 0.2357 m_arm) l^3 ) )
```

It is compared with the 1/rev (imbalance) and blade-passing frequency bands over the range of rotor speeds the achievable cases use. An arm frequency inside either band, with a 10 % margin, is raised as a warning.

Arm analysis is a switch of its own. A rotor on a mast or directly on the body has no arm to check.

## 16. Load cases

For each enabled mass case, each altitude station and each group of equally loaded rotors, the standard set is:

| Case | Condition | Generated when |
| --- | --- | --- |
| HOVER 1g | Hover at 1 g | Always |
| HOVER +n, -n | Hover at the maximum and minimum load factor | Always |
| FWD 0.5 VH, VH 1g | Level flight at half and full maximum speed | Maximum speed above zero |
| FWD VH +n, -n | Manoeuvres at maximum speed | Maximum speed above zero |
| FWD VNE 1g | Level flight at the never-exceed speed | Never-exceed factor above 1 |
| GUST up, down | Vertical gust in hover and at maximum speed, controls frozen | Gust velocity above zero |
| CONTROL | Trim thrust plus the control fraction, hover and maximum speed | More than one rotor and control fraction above zero |
| OVERSPEED | Hover at the overspeed factor | Collective control and factor above 1 |
| MAX RPM static | Rotor run at maximum drive speed, no trim | Fixed pitch |
| ROTOR OUT | Worst surviving-rotor share | Switched on, and a balanceable failure exists |

User cases are added as entered: mass case, altitude, true airspeed, load factor, gust and rotor-speed factor. With the standard set switched off the analysis runs on user cases alone.

Two sweeps are computed alongside for the performance page: thrust from 30 % to 180 % of the hover share, and speed from zero to 110 % of the maximum.

## 17. Assumptions and where they hold

| Assumption | Holds when | Outside that range |
| --- | --- | --- |
| Flap bending only | Loads are dominated by thrust and flapping | Lead-lag and torsion loads, pitch-link loads and their couplings are absent |
| No blade torsion | Torsionally stiff blades | Elastic twist changes the air loads on soft blades; pitch-flap flutter is not found |
| Linear lift to cl_max, flat beyond | Blade loading C_T / sigma below about 0.12 | Stall is abrupt in reality; dynamic stall and stall flutter are not modelled |
| Prandtl-Glauert, capped at Mach 0.85 | Tip Mach below about 0.85 | Drag rise and shock effects are missing; flagged above 0.9 |
| Uniform plus linear inflow in forward flight | Advance ratio from about 0.1 to 0.35 | No blade-vortex interaction at low speed; inaccurate above 0.4 |
| Momentum inflow | Hover, climb and forward flight | Vortex-ring state and steep descent are not modelled |
| Isolated rotors | Rotors well separated | Tandem and coaxial overlap losses and multirotor interference are not computed |
| Isolated-rotor trim, level disc | Loads at a given thrust | No free-flight trim, no fuselage attitude, no tail rotor |
| Small flap angles | Tip deflection below about 10 % of the radius | The small-angle geometry becomes approximate; flagged |
| Rigid hub and shaft, no drive dynamics | Blade loads | No ground or air resonance, no drive-train torsion |
| Arm as a clamped tube with a tip mass | Simple tubular frames | Plate frames, folding joints and landing loads need their own analysis |

## References

- Glauert, H., A General Theory of the Autogyro, ARC R&M 1111, 1926.
- Drees, J. M., A Theory of Airflow Through Rotors and its Application to Some Helicopter Problems, 1949.
- Gessow, A., and Myers, G. C., Aerodynamics of the Helicopter, 1952.
- Wright, A. D., Smith, C. E., Thresher, R. W., and Wang, J. L. C., Vibration Modes of Centrifugally Stiffened Beams, Journal of Applied Mechanics, 1982.
- Bramwell, A. R. S., Done, G., and Balmford, D., Bramwell's Helicopter Dynamics, 2001.
- Johnson, W., Helicopter Theory, 1980.
- Leishman, J. G., Principles of Helicopter Aerodynamics, 2006.
