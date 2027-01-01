# Theory: fixed wing

This chapter states every equation the fixed-wing solver uses, in the order the program applies them, together with the assumption behind each and the range in which it holds. Symbols are written in plain text so the chapter reads the same in the program, on GitHub and in print.

## 1. Scope, axes and units

The model is a flexible, cantilevered semi-wing on a rigid fuselage, trimmed in symmetric flight by a balancing surface. Left and right wings are mirror images; roll cases add an antisymmetric increment.

| Item | Convention |
| --- | --- |
| x | Aft, measured from the wing root leading edge |
| y | Out along the right wing, 0 at the centre line |
| z | Up |
| eta | Span fraction, y divided by the semi-span (0 root, 1 tip) |
| Units | SI inside the solver and in every file; US units are a display and export option |

## 2. Atmosphere and speeds

The International Standard Atmosphere is used from sea level to 20 km: a temperature lapse of 6.5 K per km to 11 km, then isothermal.

```
T   = 288.15 - 0.0065 h                                  h <= 11 000 m
p   = 101325 (T / 288.15)^5.25588
T   = 216.65,  p = 22632 exp( -(h - 11000) g / (R T) )   h >  11 000 m
rho = p / (R T)          R = 287.053 J/(kg K)
a   = sqrt(1.4 R T)
```

All design speeds are equivalent airspeeds (EAS). Dynamic pressure, true airspeed and Mach number follow from

```
q     = 1/2 rho0 V_EAS^2          rho0 = 1.225 kg/m3
V_TAS = V_EAS sqrt(rho0 / rho)
M     = V_TAS / a
```

The Mach number used for the aerodynamics is capped at the limit set under Solver settings (0.85 by default). A case flown above it is still solved, at the capped value, and flagged.

## 3. Planform

The wing is defined either as a single trapezoid (span, root and tip chord, quarter-chord sweep, root and tip incidence) or as a station table: any number of stations, each with span fraction, chord, leading-edge position and incidence. Chord, leading edge and incidence vary linearly between stations, so a pair of stations is one straight panel and a cranked, forward-swept or compound-taper wing needs only its corner stations.

Reference quantities are integrated exactly over the piecewise-linear planform (Simpson's rule between stations is exact for these integrands):

```
S       = 2 * integral( c dy )                over the semi-span
MAC     = (2 / S) * integral( c^2 dy )
y_MAC   = (2 / S) * integral( c y dy )
x_LEMAC = (2 / S) * integral( c x_LE dy )
```

The elastic axis lies at a constant chord fraction, `x_EA = x_LE + e c`. The structural beam is a straight line from the root elastic-axis point to the tip elastic-axis point; its sweep angle Lambda is the mean sweep of the elastic axis. For a cranked wing this is an approximation: the kinks in the real load path are not modelled.

## 4. Structural model

### Beam elements

The semi-wing is divided into N equal strips (24 by default, 6 to 80). Each strip is one beam element of length `l = dy / cos(Lambda)` along the swept axis. A node has three degrees of freedom:

| Symbol | Meaning |
| --- | --- |
| w | Vertical deflection of the elastic axis |
| phi | Bending slope dw/ds along the beam |
| theta | Twist about the beam axis |

Bending uses the Euler-Bernoulli element with cubic Hermite shape functions, torsion the St Venant element with linear shape functions:

```
          EI  |  12    6l   -12    6l  |                 GJ |  1  -1 |
K_bend = ---- |  6l   4l^2  -6l   2l^2 |       K_tors = ---- | -1   1 |
          l^3 | -12   -6l    12   -6l  |                  l
              |  6l   2l^2  -6l   4l^2 |
```

EI and GJ are taken at the element mid-point. The root node is clamped (w = phi = theta = 0). Shear deformation, warping restraint and chordwise bending are neglected, which is appropriate for wings of aspect ratio above about 3.

### What the airflow sees

A section cut streamwise rotates by

```
alpha_e = theta cos(Lambda) - phi sin(Lambda)
```

The second term is the bend-twist coupling of a swept wing: bending an aft-swept wing upward rotates streamwise sections nose-down.

### Section properties

Three sources are available.

**Sized wing box.** A rectangular two-cover box of width `w = (box chord fraction) c` and height `h = (thickness ratio) c (height factor)`, with skin thickness t_s and web thickness t_w varying linearly from root to tip:

```
I     = 2 w t_s (h/2)^2 + 2 t_w h^3 / 12
A_enc = w h
J     = 4 A_enc^2 / (2 w / t_s + 2 h / t_w)        Bredt-Batho, single cell
EI    = E I          GJ = G J
m     = rho_mat (2 w t_s + 2 h t_w) * (non-optimum factor)
```

The non-optimum factor (2.0 by default) accounts for stringers, ribs, joints, leading and trailing edges and systems that an idealised box leaves out.

**Root and tip values.** EI, GJ, mass per length and the allowable bending moment and torque, interpolated linearly.

**Station table.** The same quantities at any number of span stations, for example imported from a structural model.

## 5. Mass model

Mass is placed at four Gauss points per element. At each point:

- **Structure**: mass per length from the section, at the section centre of gravity (a chord fraction), with the section radius of gyration about that point.
- **Fuel**: the wing fuel of the mass case, spread between the tank's inboard and outboard limits in proportion to the local chord squared (a constant tank cross-section fraction), at the fuel centre of gravity, with a pitch radius of gyration of 0.15 c.
- **Point masses**: engines, stores and tip tanks, each at a span fraction and a chordwise offset from the elastic axis, with an optional pitch inertia.

Each lump of mass m at chordwise offset d aft of the elastic axis, with pitch inertia I_cg about its own centre, contributes

```
z_m = N_w u - d N_alpha u                       vertical displacement of the lump
M  += m N_z^T N_z + I_cg N_alpha^T N_alpha      N_z = N_w - d N_alpha
f_g -= g m N_z^T                                1 g inertia load
```

where N_w and N_alpha are the shape-function rows for deflection and streamwise twist. This is a consistent mass matrix that carries the inertial coupling between bending and torsion, which is what drives flutter.

## 6. Steady aerodynamics

### Vortex lattice (default)

Each strip carries one horseshoe vortex: a bound segment along the local quarter-chord line and two legs trailing straight aft to infinity (the Weissinger L-method). Flow tangency is enforced at one control point per strip, at the chord fraction

```
x_cp / c = 1/4 + a0 / (4 pi)
```

which is the three-quarter chord for a section lift-curve slope a0 of 2 pi and moves forward for a lower slope, so the strip reproduces the section slope the user entered.

The upwash at a control point from a unit horseshoe vortex with bound segment A-B is, with r1 and r2 the in-plane vectors from A and B to the point,

```
            1    [ r0 . (r1/|r1| - r2/|r2|)     1 + r1x/|r1|     1 + r2x/|r2| ]
w  =  ------- * [ ------------------------  -  ------------  +  ------------ ]
       4 pi     [        r1 x r2                    r1y              r2y      ]
```

where r0 = B - A. The first term is the bound segment, the other two the trailing legs. The left wing is represented by an image vortex: added for symmetric loading, subtracted for antisymmetric loading (roll, aileron).

With the influence matrix D (upwash at strip i from unit circulation at strip j), flow tangency `D Gamma = -V alpha` and the Kutta-Joukowski law `L_i = rho V Gamma_i dy` give the strip lift

```
L = q A alpha          A = -2 dy D^-1
```

### Compressibility

The Prandtl-Glauert rule is applied by stretching the geometry: spanwise coordinates are multiplied by `beta = sqrt(1 - M^2)` before the influence matrix is built, and the result is divided by beta. Sweep and aspect-ratio effects on the compressibility correction are therefore included.

### Strip theory (option)

Each strip acts alone with the two-dimensional slope: `A_ii = a0 c_i dy / beta`. It is offered for comparison with classical closed-form results and is used by the validation suite. It over-predicts the lift of a finite wing.

### Section pitching moment

The section zero-lift pitching moment adds `M_0,i = q cm0 c_i^2 dy` on each strip, nose-up positive. Strip lift acts at the quarter chord, a distance `x_ac - x_ea` ahead of the elastic axis.

## 7. Static aeroelastic coupling

The structure is condensed to the strips. Solving the stiffness matrix for unit lift and unit moment on each strip gives two flexibility matrices, the streamwise twist of strip i caused by unit lift or unit pitching moment on strip j:

```
C_L = N_alpha K^-1 F_L        F_L = N_w^T - (x_ac - x_ea) N_alpha^T
C_M = N_alpha K^-1 N_alpha^T
```

Aerodynamics and structure then close the loop:

```
L       = q A (alpha_r + alpha_e)                     air load from total incidence
alpha_e = C_L L + C_M M_0 + n alpha_g                 elastic twist from all loads
```

where alpha_r is the rigid incidence, n the load factor and alpha_g the twist under a 1 g inertia load. Eliminating L:

```
(I - q C_L A) alpha_e = q C_L A alpha_r + C_M M_0 + n alpha_g
```

One factorisation of the matrix on the left serves every right-hand side of a flight point. The program solves three unit problems and superposes them:

| Unit problem | Rigid incidence | Extra loading |
| --- | --- | --- |
| Angle of attack | 1 rad on every strip | none |
| Zero-alpha | Built-in incidence and twist | Section pitching moment |
| Inertia | none | 1 g inertia twist |

```
L = alpha L_alpha + L_0 + n L_n
```

This is why a flexible wing has a different lift-curve slope from a rigid one. The **flexible lift-curve slope** `2 sum(L_alpha) / (q S)` is reported for every case and feeds the gust formula.

## 8. Trim

For each case the root angle of attack alpha and the balancing tail load P are found from two equations, vertical force and pitching moment about the centre of gravity:

```
alpha S_a + S_0 + n S_n + P       = n W
alpha M_a + M_0 + n M_n - l_t P   = 0
```

S are the summed wing lifts of the three unit problems (both wings), M their moments about the centre of gravity (nose-up positive, including the section pitching moment), and l_t the distance from the centre of gravity to the tail's centre of pressure, taken as `x_LEMAC + 0.25 MAC + tail arm - x_cg`. The centre of gravity of each mass case is given as a fraction of the mean aerodynamic chord.

Two special cases:

- **Negative tail arm** places the balancing surface ahead of the wing (a canard). The same equations apply; canard downwash on the wing is not modelled.
- **No balancing surface.** The wing carries the whole load: `alpha = (n W - S_0 - n S_n) / S_a`, and the pitching-moment equation is not satisfied. The program reports this as a finding. Tailless trim by elevons or reflex is not computed.

Tail lift-curve slope, downwash and elevator angle are not needed: the tail is a point force that balances the aircraft.

## 9. Aileron

An aileron of chord fraction E over part of the span is represented by thin-aerofoil theory. With `cos(t) = 2E - 1`:

```
tau      = 1 - (t - sin t) / pi              change in zero-lift angle per unit deflection
cm_delta = -1/2 sin t (1 - cos t)            section moment about the quarter chord per radian
```

A deflection delta adds an effective incidence `tau delta` and a pitching moment `q cm_delta c^2 dy delta` on the strips the aileron covers (in proportion for a partly covered strip). The increment is solved with the antisymmetric influence matrix and its own coupled system, then added to the symmetric solution. Roll cases therefore represent roll initiation: steady symmetric flight plus the abrupt aileron load, without roll damping.

## 10. Internal loads

The wing is cut at each node and everything outboard is summed (the force-summation method):

```
V(y_k)  = sum( L_i ) - n g sum( m_j )
M_x     = sum( (y - y_k) F )                  about the streamwise axis through the cut
M_y     = sum( -(x - x_ea,k) F ) + sum( M_0 ) about the spanwise axis through the cut
```

with F the net vertical force of each strip lift (at the quarter chord) and each mass lump (at its own chordwise position). The two moments are resolved into beam axes:

```
bending = M_x cos(Lambda) - M_y sin(Lambda)
torque  = M_x sin(Lambda) + M_y cos(Lambda)
```

Fuel and wing-mounted masses carry inertia loads opposite to lift and therefore relieve bending. That is why a zero-fuel case can govern the inner wing.

The deformed shape follows from the same stiffness solve: `u = n u_g + U_L L + U_M M`.

## 11. Margins of safety

Limit loads are multiplied by the ultimate factor (1.5 by default) and compared with the allowables.

**Wing box.**

```
sigma    = M_ult (h/2) / I                           cover stress
q_t      = T_ult / (2 A_enc)                         torsion shear flow
tau_skin = q_t / t_s
tau_web  = (q_t + V_ult / (2 h)) / t_w
```

Skin buckling between stringers, when enabled, limits the compression allowable:

```
sigma_cr = K E (t_s / b)^2            K = 3.62 for long, simply supported panels
F_c      = min(F_cy, sigma_cr)
```

| Check | Margin |
| --- | --- |
| Cover tension | `F_tu / sigma - 1` |
| Cover compression with shear | `2 / (R_c + sqrt(R_c^2 + 4 R_s^2)) - 1`, with `R_c = sigma / F_c`, `R_s = tau_skin / F_su` |
| Spar web shear | `F_su / tau_web - 1` |

The compression-shear margin is the exact solution of the interaction `R_c + R_s^2 = 1`. The lowest of the three is the section margin, and the check that produced it is named in the results.

**Other stiffness sources.** With allowable bending moment and torque given,

```
MS = 1 / sqrt( (M_ult / M_allow)^2 + (T_ult / T_allow)^2 ) - 1
```

A margin below zero means the section does not carry ultimate load. Margins are capped at 99 for display.

## 12. Divergence

The coupled matrix `I - q C_L A` becomes singular when q equals the reciprocal of an eigenvalue of `C_L A`. The divergence dynamic pressure is

```
q_D = 1 / mu_max           mu_max = largest positive real eigenvalue of C_L A
V_D,EAS = sqrt(2 q_D / rho0)
```

Because A depends on Mach number, the Mach number is iterated until it matches the divergence speed at the altitude in question. A wing with no positive real eigenvalue (a sufficiently aft-swept wing) cannot diverge and is reported so.

## 13. Aileron effectiveness and reversal

The rolling moment of the flexible wing per unit aileron angle is divided by that of the rigid wing:

```
effectiveness = sum( y_i L_flex,i ) / sum( y_i L_rigid,i )
```

It is evaluated over speed; the reversal speed is where it crosses zero. The value at the dive speed VD is reported, and less than half the rigid effectiveness is flagged.

## 14. Normal modes

Natural frequencies and mode shapes solve `K phi = omega^2 M phi` for each fuel state, with the consistent mass matrix of section 5. Modes are mass-normalised. Six modes are kept by default (2 to 12).

## 15. Flutter

### Unsteady strip aerodynamics

Each strip is a typical section of semi-chord b whose elastic axis lies a semi-chords aft of mid-chord (`a = 2 e - 1`). For harmonic motion at frequency omega and reduced frequency `k = omega b / V`, Theodorsen's lift (up) and moment about the elastic axis (nose-up), per unit span, are

```
L = pi rho b^2 [ -w'' + V alpha' - b a alpha'' ]
  + 2 pi rho V b C(k) [ -w' + V alpha + b (1/2 - a) alpha' ]

M = pi rho b^2 [ -b a w'' - V b (1/2 - a) alpha' - b^2 (1/8 + a^2) alpha'' ]
  + 2 pi rho V b^2 (a + 1/2) C(k) [ -w' + V alpha + b (1/2 - a) alpha' ]
```

Primes are time derivatives, w is the elastic-axis deflection (up) and alpha the streamwise twist. The first bracket in each is the non-circulatory (apparent mass) part, the second the circulatory part. C(k) is the Theodorsen function,

```
C(k) = H1(k) / ( H1(k) + i H0(k) )            Hankel functions of the second kind
```

evaluated from Bessel series up to k = 8 and from R. T. Jones' approximation beyond. The circulatory part is scaled by `a0 / (2 pi)` when the section slope differs from 2 pi.

These forces are projected onto the normal modes to give the generalised aerodynamic matrix Q(omega, V).

### p-k solution

In modal coordinates, with mass-normalised modes, natural frequencies omega_n and structural damping g_s:

```
[ p^2 I + diag( omega_n^2 (1 + i g_s) ) - Q(omega, V) ] q = 0
```

At each speed and for each mode the program iterates: evaluate Q at the current frequency, solve the complex eigenvalue problem, take the root nearest the one being tracked, set omega to its imaginary part, repeat until the frequency stops changing. The result for each mode is

```
frequency = Im(p) / (2 pi)
damping g = 2 Re(p) / Im(p)        positive = unstable
```

Roots are tracked from zero speed up to 2.5 times VD (true airspeed at the altitude density) in 90 steps by default. **Flutter speed** is where a damping curve first crosses zero from below, found by linear interpolation; the lowest crossing over all modes is reported with its frequency and mode.

The aerodynamics here are incompressible strip theory without tip-loss correction. That matches the classical benchmarks and is usually conservative for high-aspect-ratio wings; see the limits chapter.

### Requirement

Flutter, divergence and reversal speeds are compared with the aeroelastic margin times VD (1.15 by default) at every altitude station for every mass case.

## 16. The V-n diagram and the load cases

### Limit load factors

| Basis | Positive limit | Negative limit | Negative limit at VD |
| --- | --- | --- | --- |
| Part 25 transport | `2.1 + 24000 / (W + 10000)`, W in lb, kept between 2.5 and 3.8 | -1.0 | 0 |
| Part 23 normal | Same expression, not above 3.8 | -0.4 times the positive limit | -1.0 |
| Part 23 utility | 4.4 | -1.76 | -1.0 |
| Part 23 aerobatic | 6.0 | -3.0 | -3.0 |
| Custom | As entered | As entered | As entered |

These follow the pattern of the regulations but are not a statement of compliance; with the Custom basis every value is yours.

### Design speeds

```
V_S1 = sqrt( 2 W / (rho0 S CL_max) )              1 g stall speed, EAS
V_A  = V_S1 sqrt(n_max)                           not above V_C
V_C  = min( V_C entered, M_C a sqrt(rho/rho0) )
V_D  = min( V_D entered, M_D a sqrt(rho/rho0) )   not below 1.02 V_C
V_B  = speed where the V_B gust line meets the stall boundary, not above V_C
```

### Gust load factors

Gust cases use the Pratt discrete-gust formula with the **flexible** lift-curve slope a_flex of section 7:

```
mu_g    = 2 (m / S) / (rho MAC a_flex)            mass ratio
K_g     = 0.88 mu_g / (5.3 + mu_g)                gust alleviation factor
delta n = K_g rho0 U_de V_EAS a_flex / (2 W / S)
```

The derived gust velocities U_de default to 20.12, 15.24 and 7.62 m/s (66, 50 and 25 ft/s) at V_B, V_C and V_D. Above 20 000 ft they reduce linearly, reaching 38/66 of the V_B value and half of the V_C and V_D values at 50 000 ft.

### Dynamic gust response

Pratt's formula assumes a rigid aircraft. The dynamic gust response flies the same gust in time with the wing free to vibrate, at V_B, V_C and V_D of every mass case and altitude. It is a separate result set. The load cases, the envelope and the margins are built from the quasi-steady cases above, unless **Gust loads in the envelope** is switched on (see below).

**Gust.** A "1 - cosine" gust of peak velocity U (the derived gust velocity of the flight point, converted to a true speed) and gradient distance H:

```
w_g(x) = (U / 2) (1 - cos(pi x / H))     for 0 <= x <= 2 H
H      = 12.5 MAC by default, the gust behind Pratt's formula
```

Each strip meets the gust when its own leading edge reaches it, so a swept wing enters root first.

**Motion.** The freedoms are the heave z of the whole aircraft and the wing's normal modes of section 14, which are clamped at a root that rides on the heaving fuselage. Pitch is not a freedom unless it is switched on (see Pitch freedom below); Pratt's formula has none either. For half the aircraft:

```
[ m/2   p' ] [ z''   ]   [ 0    0     ] [ z   ]   [ sum of the strip lift ]
[ p     I  ] [ eta'' ] + [ 0    w_i^2 ] [ eta ] = [ generalised air loads ]

p_i = share of the wing mass that mode i carries in heave
```

**Aerodynamics.** The steady influence matrix A of section 6 gives the strip lift for an effective angle of attack, so a slow gust ends at the static aeroelastic answer of section 7:

```
L         = q A alpha_eff + the apparent-mass terms of section 15
alpha_qs  = alpha - z_dot / V + b (1/2 - a) alpha_dot / V        at the three-quarter chord
alpha_eff = Wagner lag of alpha_qs + Kussner lag of w_g / V
Wagner      phi(s) = 1 - 0.165 exp(-0.0455 s) - 0.335 exp(-0.3 s)
Kussner     psi(s) = 1 - 0.236 exp(-0.058 s) - 0.513 exp(-0.364 s) - 0.171 exp(-2.42 s)
```

with s the distance travelled in semi-chords. These are R. T. Jones' approximations for a two-dimensional aerofoil, and s is counted in each strip's own semi-chord. Solver settings > Lift build-up offers his functions for a finite wing instead:

```
aspect ratio 6    phi(s) = 1 - 0.361 exp(-0.381 s)
                  psi(s) = 1 - 0.448 exp(-0.290 s) - 0.272 exp(-0.725 s) - 0.193 exp(-3.00 s)
aspect ratio 3    phi(s) = 1 - 0.283 exp(-0.540 s)
                  psi(s) = 1 - 0.679 exp(-0.558 s) - 0.227 exp(-3.20 s)
```

They are blended linearly in 1 / aspect ratio between 3, 6 and infinity (the two-dimensional pair); below 3 the functions for 3 are used. Here s is counted in semi-chords of the centre-line chord for every strip, as in the source. The steady lift of the finite wing is already in A, so these functions tend to 1. On a finite wing the gust lift builds up faster, and so does the lift from the wing's own motion, which relieves the load; the two changes largely cancel, and the limits chapter gives figures.

Each exponential becomes one state variable per strip. The equations are linear and are integrated with the trapezoidal rule, which is stable for every mode.

**Loads.** Shear, bending and torque at each node are summed outboard from the air loads and from the inertia force of every mass lump with its own acceleration, as in section 10. The program reports the largest increment at every station, the load-factor increment at the fuselage, and the time histories at the root. All of these are increments about 1 g flight. The model is linear, so a down gust gives the same values with the sign reversed.

**Comparison.** Next to each result stands the increment of the matching quasi-steady gust case (that case minus 1 g flight). Their ratio at the wing root is the dynamic factor. It differs from 1 for three reasons: the wing vibrates, so its mass does not follow the fuselage at once; the elastic wash-out of a swept wing takes time to develop, so the lift starts at the rigid value; and the wing meets the gust root first. Torque inboard of an engine mounted ahead of the wing can differ by much more than the bending: the quasi-steady case lets the inertia of the engine relieve the torque at the moment of peak lift, and on a vibrating wing the two do not coincide. The factor is largest when the time to cross the gust is close to the period of the first bending mode. A finding is raised when 1 g plus or minus the dynamic increment is more than 2 % larger in magnitude than the largest load of the static envelope at a station.

### Tuned discrete gusts

Current transport rules (14 CFR 25.341(a) and CS 25.341(a)) do not fix the length of the gust. They ask for a family of 1 - cosine gusts and for the length that gives the largest response of each load. FlexLoads flies this family when **Tuned gust lengths** is switched on under Design criteria. It uses the simulation above, at the same flight points.

```
w_g(s) = (U_ds / 2) (1 - cos(pi s / H))      for 0 <= s <= 2 H
H      = 30 ft to 350 ft (9.1 m to 106.7 m), twelve lengths in equal ratio
U_ds   = U_ref F_g (H / 350 ft)^(1/6)         design gust velocity, equivalent airspeed
U_ref  = 56 ft/s at sea level, 44 ft/s at 15 000 ft, 20.86 ft/s at 60 000 ft,
         linear in between; half of this at V_D
F_g    = F_g0 + (1 - F_g0) altitude / Z_mo    flight profile alleviation factor
F_g0   = (F_gz + F_gm) / 2                    its value at sea level
F_gz   = 1 - Z_mo / 250 000 ft
F_gm   = sqrt(R2 tan(pi R1 / 4))
R1     = maximum landing weight / maximum take-off weight
R2     = maximum zero-fuel weight / maximum take-off weight
```

The rule gives one reference velocity for speeds from V_B to V_C, so the V_B and V_C points use the same one. Z_mo is the maximum altitude of the design criteria. R1 and R2 are entered there; the value 1 gives the least relief.

For each flight point the program keeps the peak load factor increment and the peak root shear, bending and torque of every gust length, the length that is critical for each, and the largest increment over all lengths at every station. Short gusts excite the wing modes and long gusts move the whole aircraft, so different loads peak at different lengths. The sweep uses a coarser time step than the single gust (60 steps per gust length and 16 per period of the highest mode). On the regional transport example its peaks are within 0.2 % of those found with the fine step.

Two limits apply. Without pitch freedom the aircraft only heaves, and the long gusts of the family are the ones that pitch matters for: switch it on for them (next section). And the same rule asks for continuous turbulence (25.341(b)), which is not computed. The results are reported next to the static envelope, and a finding is raised when they exceed it, by the same measure as for the single gust.

### Pitch freedom

With **Pitch freedom** switched on under Design criteria, the aircraft pitches about its centre of gravity as well as heaving. The pitch angle theta, nose up, is one more coordinate. It moves every wing strip and every mass lump, so the air loads and the inertia of the wing follow from the equations above:

```
strip displacement   z - (x_ea - x_cg) theta          strip incidence   theta
pitch inertia        I_yy = m (k L_f)^2
k = radius of gyration as a share of the fuselage length L_f (Tail and Fuselage)
```

Three things act on the pitch that the wing model does not hold.

**Balancing surface.** A quasi-steady lift on its area S_t, a distance l_t behind the centre of gravity:

```
L_t     = q S_t a_t alpha_t
alpha_t = (1 - e) (theta - z_dot / V) + l_t theta_dot / V
          + e (l_t / V) (theta_dot - z_ddot / V)
          + (1 - e) w_g(t - tau_t) / V
e       = 2 a_w / (pi A), at most 0.8, and zero for a surface ahead of the wing
a_t     = entered lift-curve slope / sqrt(1 - M^2)
```

The first line is the incidence less the wing's downwash, and the surface's own motion. The second is the downwash lag: the wing's downwash reaches the surface l_t / V late. The third is the gust, which the surface meets later than the wing by its distance aft, less the downwash of the wing's own gust lift. e is the downwash gradient behind an elliptically loaded wing, with a_w the lift-curve slope of the wing from the influence matrix and A its aspect ratio. The surface has no lift lag of its own and is rigid.

**Fuselage.** A nose-up moment in proportion to the incidence at the centre of gravity, Munk's moment of a body of revolution:

```
M_f     = 2 q (k2 - k1) Vol (theta - z_dot / V + w_g / V)
Vol     = pi d^2 L_f / 6       a spheroid of the fuselage's length and diameter
k2 - k1 = Lamb's apparent-mass coefficients for length over diameter: 0.87 at 6, 0.94 at 10
```

**Neutral point.** Wing, balancing surface and fuselage together fix the neutral point of the rigid aircraft. If a neutral point is entered under Tail and Fuselage, the fuselage moment is replaced by the one that puts the neutral point there; the wing and the balancing surface stay as they are. The findings give the neutral point used, the smallest static margin and an estimate of the short period. A flight point whose centre of gravity lies behind the neutral point is not simulated, and a finding says so.

The run lasts at least three quarters of a short period after the gust, so that the rebound is inside it.

What pitch changes. The balancing surface adds its own gust lift, so the load factor rises by about its share of the aircraft's lift slope. The aircraft turns nose-down into a long gust, which lowers the first peak of the wing loads, and it is still nose-down when the gust has passed, which gives a rebound of the opposite sign. The rebound is larger for a more stable aircraft. The limits chapter gives figures.

### Gust loads in the envelope

With **Gust loads in the envelope** switched on under Design criteria, every flight point of the dynamic gust response adds load cases:

| Case | Shear, bending and torque at every station |
| --- | --- |
| DYN + and DYN - | 1 g flight plus and minus the largest increment in the design gust |
| TUN + and TUN - | 1 g flight plus and minus the largest increment over the tuned gust lengths, when they are flown |

The increment at a station is the largest value of each load during the gust, in either direction of gust. Shear, bending and torque are each at their own peak, and so is every station, although the peaks need not occur at the same instant. A case of this kind is therefore an envelope in itself. That is on the safe side for the margins, which use the magnitude of each load, but it is not a set of loads in balance: its angle of attack, lift distribution, deflection and twist are those of 1 g flight, and it is left out of the NASTRAN export. The load factor shown is 1 plus or minus the largest increment at the fuselage.

These cases take part in the envelope, the margins, the list of critical cases and the bending-torque plot like any other. The comparison findings and the Gust Response page still compare the dynamic loads with the envelope of the quasi-steady cases alone.

A
### Cases generated

For every enabled mass case and every altitude station:

| Family | Cases | Switch |
| --- | --- | --- |
| Manoeuvre | Positive limit n at V_A, V_C, V_D; negative limit n at V_A, V_C, V_D | Manoeuvre cases |
| Level | 1 g at V_C | Manoeuvre cases |
| Gust | 1 plus and minus delta n at V_B, V_C, V_D | Gust cases |
| Roll | Two thirds of positive limit n with the aileron up and down at V_A, V_C, V_D | Roll cases |
| Dynamic gust | 1 g plus and minus the peak dynamic increments at V_B, V_C, V_D (DYN, and TUN for the tuned gust lengths) | Gust loads in the envelope |

For every mission segment (its own weight, fuel, Mach number and altitude): 1 g, gust up and down, limit manoeuvre up and down.

**User cases** are added exactly as entered: mass case, altitude, equivalent airspeed, load factor, optional gust velocity (its Pratt increment is added to the load factor) and aileron angle. With every generated family switched off, the analysis runs on user cases alone.

### Stall-limited cases

A case whose aircraft lift coefficient `n W / (q S)` lies more than 3 % beyond CL max (or CL min for negative load factors) cannot be reached in steady flight. It is solved and listed, marked stall-limited, and left out of the loads envelope and the margins.

## 17. Envelope and findings

After all cases are solved (in parallel on all processor cores), the program records at every station the largest and smallest shear, bending moment and torque and the case responsible for each, and the lowest margin with its case and failure mode. The bending-torque plot shows every case at one station with its convex hull: the cases on the hull are the ones a stress analyst needs.

Findings are raised for negative or low margins, flutter, divergence or reversal below the required speed, low aileron effectiveness at VD, tip deflection beyond the range of linear beam theory, stall-limited and Mach-capped cases, dynamic and tuned gust loads beyond the envelope of the quasi-steady cases (a warning, or a note when those loads are part of the envelope), the pitch data used, and questionable inputs.

## 18. Assumptions and where they hold

| Assumption | Holds when | Outside that range |
| --- | --- | --- |
| Linear, attached, inviscid flow | Lift coefficients below stall, no shocks | Loads are too high near stall and unreliable in transonic flow |
| Prandtl-Glauert compressibility | Mach below about 0.7 for thick wings, to 0.85 with care | Use CFD or tunnel data for transonic loads |
| One chordwise vortex row | Loads and spanwise distribution | Chordwise pressure distribution is not available |
| Straight Euler-Bernoulli beam | Aspect ratio above about 3, modest crank | Low-aspect-ratio and delta wings need a plate or shell model |
| Small deflections | Tip deflection below 10 to 15 % of the semi-span | Follower forces and geometric stiffening are missed |
| Clamped root, rigid fuselage | Wing modes well separated from fuselage modes | Whole-aircraft flutter and body-freedom flutter are not found |
| Quasi-steady manoeuvres; gusts by Pratt's formula and by a simulation with heave, optional pitch and the wing modes, for one gust or the tuned family of gust lengths | Preliminary design | Continuous turbulence, control-system action and fuselage flexibility need a full dynamic loads analysis |
| Pitch in a gust from an estimated downwash, Munk's fuselage moment and a radius of gyration, stick fixed | A conventional tail-aft layout with known stability data to check against | Enter the neutral point; the rebound after a long gust depends on it |
| Dynamic gust cases hold the peak of each load at each station together | Margins, which use magnitudes | Not a balanced load set for a finite-element model |
| Wagner and Kussner lags of a two-dimensional aerofoil, or of a finite wing chosen by aspect ratio, on the steady influence matrix | Transport wings, where the two choices differ by a few per cent | The finite-wing functions were derived for elliptic wings; neither choice has been compared with a measured gust response |
| Incompressible strip unsteady aerodynamics | High aspect ratio, low Mach | Compressible, low-aspect-ratio or T-tail flutter needs a doublet-lattice method |
| Tail as a point force | Wing loads | Tail, fuselage and control-surface loads are not produced |
| Idealised two-cover box | Trade studies | No fatigue, damage tolerance, joints, cut-outs or local effects |

## References

- Theodorsen, T., General Theory of Aerodynamic Instability and the Mechanism of Flutter, NACA Report 496, 1935.
- Weissinger, J., The Lift Distribution of Swept-Back Wings, NACA TM 1120, 1947.
- Goland, M., The Flutter of a Uniform Cantilever Wing, Journal of Applied Mechanics, 1945; Goland and Luke, 1948.
- Pratt, K. G., and Walker, W. G., A Revised Gust-Load Formula, NACA Report 1206, 1954.
- Jones, R. T., The Unsteady Lift of a Wing of Finite Aspect Ratio, NACA Report 681, 1940 (approximations of the Wagner and Kussner functions, for a two-dimensional aerofoil and for wings of aspect ratio 3 and 6; taken as quoted in NACA Report 1010).
- Sears, W. R., and Sparks, B. O., On the Reaction of an Elastic Wing to Vertical Gusts, Journal of the Aeronautical Sciences, 1941 (the two-term Kussner function that NACA Report 1010 used; FlexLoads uses it only in the check against that report).
- Houbolt, J. C., A Recurrence Matrix Solution for the Dynamic Response of Aircraft in Gusts, NACA Report 1010, 1951 (the flexible aircraft the gust response is checked against).
- 14 CFR 25.341, Gust and turbulence loads, Amendment 25-141, and the matching CS 25.341 (the tuned discrete gust).
- Munk, M. M., The Aerodynamic Forces on Airship Hulls, NACA Report 184, 1924, and Lamb, H., Hydrodynamics (the fuselage moment and its apparent-mass coefficients).
- Bisplinghoff, R. L., Ashley, H., and Halfman, R. L., Aeroelasticity, 1955.
- Hassig, H. J., An Approximate True Damping Solution of the Flutter Equation by Determinant Iteration, Journal of Aircraft, 1971 (the p-k method).
- Katz, J., and Plotkin, A., Low-Speed Aerodynamics, 2001.
