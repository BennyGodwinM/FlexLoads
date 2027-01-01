<p align="center"><img src="docs/media/logo.svg" width="112" height="112" alt="FlexLoads logo"></p>

# FlexLoads

An aeroelastic loads workbench for Windows, for the preliminary design of aircraft, helicopters and multirotors. It couples the air loads to the flexible structure, runs the whole flight envelope, and reports the loads, the margins and the structural problems it finds.

It is written in Rust, runs offline as a single program with no runtime to install, and is released under the MIT license.

> FlexLoads is a preliminary-design tool. It is not certified, and its results are not a substitute for the loads, flutter and strength substantiation an airworthiness authority requires. Read [Limits of the method](docs/limits.md) before relying on a number.

## What it does

**Fixed wing**

- Static aeroelastic trim: a vortex-lattice (Weissinger) or strip-theory wing coupled to a bending and torsion beam, solved for the flexible shape.
- Load cases for the full envelope: V-n manoeuvre cases, Pratt gusts, rolling cases and mission segments, for every mass case and altitude, under Part 25, Part 23 or your own criteria.
- Dynamic gust response: the aircraft flown through the design gust in time, with heave, optional pitch and the wing modes, next to the quasi-steady gust cases. Optionally the tuned family of gust lengths of 14 CFR / CS 25.341(a), and optionally with the peak dynamic loads added to the envelope and the margins.
- Shear, bending and torque along the span, the loads envelope, and margins of safety for covers, webs and skin buckling of a wing box.
- Divergence, aileron reversal and flutter (p-k method with Theodorsen aerodynamics).

**Rotors and multirotors**

- A rotating flap-bending blade (finite elements with centrifugal stiffening), hingeless or articulated, with pre-cone.
- Blade-element air loads with momentum inflow in hover and Glauert inflow with a linear gradient in forward flight.
- Trim by collective and cyclic pitch or by rotor speed, any number of rotors anywhere on the airframe, thrust sharing about the centre of gravity, rotor-out cases.
- Blade and arm loads and margins, hub loads, vibratory strain, the fan plot and resonance checks.

**Workbench**

- A ribbon interface with a model tree, 3D view of the loaded shape, plots, case table and findings list, in a dark OLED or a light theme.
- Nothing about the configuration is fixed: planform tables, station properties, rotor layouts, criteria and user-defined load cases are all open.
- Built-in training: guided tutorials, the full user guide and the theory chapters with every equation.

## Worked examples

Three complete analyses built from published data on real vehicles are included as templates and written up in [Worked examples](docs/examples.md), with a [walkthrough video](docs/media/flexloads-examples.mp4):

| Example | Based on | Cases |
| --- | --- | --- |
| Regional turboprop wing | ATR 72-600 class | 410 |
| Hingeless helicopter rotor | Bo 105 class | 52 |
| Heavy hexacopter | Matrice 600 Pro class | 61 |

Every input is labelled as published, derived or estimated. They are independent models, not manufacturer data.

## Documentation

The guide is also online at https://bennygodwinm.github.io/FlexLoads/.

| Chapter | |
| --- | --- |
| [User guide](docs/user-guide.md) | Installing, the workbench, building a model, running, reading results, the command line |
| [Theory: fixed wing](docs/theory-fixed-wing.md) | Every equation of the wing solver |
| [Theory: rotors and multirotors](docs/theory-rotorcraft.md) | Every equation of the rotor solver |
| [Worked examples](docs/examples.md) | Three real vehicles, end to end |
| [Validation](docs/validation.md) | The 51 checks against closed-form results and published benchmarks |
| [Limits of the method](docs/limits.md) | What is not modelled |

The same chapters are inside the program (Learn tab) and are installed as web pages.

## Interfaces

Loads are written as JSON, CSV and Nastran bulk data (`FORCE`/`MOMENT` cards), and as an HTML report.

Connector profiles exist for AVIDES, ORION and ALDER, among others. **Their file formats are assumed, not verified:** no public specification was available to check against, so these profiles write FlexLoads' documented neutral formats to an exchange folder. Set the format each tool actually reads and confirm a round trip before depending on one.

## Installing

Run `FlexLoads-<version>-setup.exe`. It installs for the current user without administrator rights, adds Start menu and optional desktop shortcuts, and registers an uninstaller. The program needs no additional runtime: it uses only libraries that are part of Windows 10 (1803) and later.

The installer and programs are not code-signed, so Windows SmartScreen may ask for confirmation the first time.

Check for Updates (Learn tab) looks at this repository's GitHub releases. It can only see public releases.

## Command line

```
flexloads-cli selftest                       run the 51 validation checks
flexloads-cli examples <folder>              write the templates and worked examples as project files
flexloads-cli run <project> --out <folder>   run a project; --format json|csv|nastran|all, --report,
                                             --connector <name>, --no-stability, --us-units
flexloads-cli docs <chapters> <site>         build the guide as a static web site
```

`run` exits with code 3 when the analysis reports an error finding, such as a negative margin, so it can gate a script.

## Building from source

Requirements: Windows 10 or 11, and Rust with the `stable-x86_64-pc-windows-gnu` toolchain. No C compiler, Windows SDK or other tool is needed.

```powershell
./build.ps1              # release build into dist\
./build.ps1 -Test        # also run the unit tests and the validation suite
./build.ps1 -Installer   # tests, then dist\FlexLoads-<version>-setup.exe
./tools/make-video.ps1   # re-render the walkthrough video (Windows PowerShell 5.1)
```

Two things in the build are deliberate and should be kept:

- `Cargo.lock` pins a few crates (`parking_lot`, `parking_lot_core`, `libloading`, `arboard`, `webbrowser`) to versions that link with the GNU toolchain's own import libraries. Build with `--locked`.
- `build.rs` in the app and installer crates provides an empty `libshlwapi.a`, which the GNU toolchain does not ship.

### Layout

| Path | |
| --- | --- |
| `crates/flexloads-core` | Solvers, load cases, margins, stability, export, validation, examples, logo. No user interface |
| `crates/flexloads-app` | The workbench (egui) |
| `crates/flexloads-cli` | Command-line runner and the guide site generator |
| `crates/flexloads-setup` | Installer and uninstaller |
| `docs` | The guide, as Markdown; `docs/media` holds the logo and the video |
| `.github/workflows` | Release build on a version tag (creates a draft release); guide site for GitHub Pages (rebuilt when the guide changes) |

## Validation

`flexloads-cli selftest`, Analysis > Validation Suite and the automated tests all run the same 51 checks: beam deflections and frequencies, lifting-line results, the Goland wing flutter benchmark, Pratt's gust factor, a published gust response of a flexible aircraft, rotating-beam frequencies, hover momentum theory, Glauert inflow and others. Each is listed with its reference and error in [Validation](docs/validation.md). A check that passes shows the building block is right; it does not validate a model you build from it.

## Privacy

FlexLoads does its work on your computer. It sends nothing about you, your models or your results to anyone.

It contacts one outside system, GitHub, and only for updates:

- When the workbench starts, it asks `api.github.com` for the latest release of the release source (by default this repository). The request carries the repository name and the fixed client name `FlexLoads-update-check`. As with any web request, GitHub sees your IP address; see the [GitHub Privacy Statement](https://docs.github.com/site-policy/privacy-policies/github-general-privacy-statement). Untick "Check when FlexLoads starts" under Learn > Check for Updates to switch this off.
- An installer is downloaded from GitHub only when you press "Download installer" in that dialog.

The installer, the uninstaller and the command-line program make no network connections. Links in the guide open in your browser when you click them.

## License

MIT. See [LICENSE](LICENSE).

Product and company names mentioned in the examples and connectors belong to their owners. FlexLoads is not affiliated with or endorsed by any of them.
