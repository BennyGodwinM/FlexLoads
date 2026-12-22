//! What the installer does to the machine, kept apart from its window so that it can be run
//! unattended and tested.
//!
//! Everything is per-user: files go to a folder the user can write, shortcuts to the user's
//! Start menu and desktop, the "Installed apps" entry to the user's registry hive. Nothing
//! needs administrator rights.
//!
//! Uninstalling removes exactly what the manifest written at install time lists, never a
//! folder wholesale, so files the user put next to the program survive.

use std::path::{Path, PathBuf};
use std::process::Command;

include!(concat!(env!("OUT_DIR"), "/payload.rs"));

pub const APP: &str = "FlexLoads";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const MAIN_EXE: &str = "FlexLoads.exe";
pub const UNINSTALLER: &str = "uninstall.exe";
const MANIFEST: &str = "install-manifest.txt";
const REG_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\FlexLoads";

#[derive(Clone, Debug)]
pub struct Options {
    pub dir: PathBuf,
    pub start_menu: bool,
    pub desktop: bool,
    /// Add the entry under Windows Settings > Installed apps.
    pub register: bool,
    /// Contents of the icon file the shortcuts use; empty for none.
    pub icon: Vec<u8>,
}

impl Default for Options {
    fn default() -> Self {
        Options { dir: existing_install().unwrap_or_else(default_dir), start_menu: true, desktop: false, register: true, icon: Vec::new() }
    }
}

pub const ICON_FILE: &str = "FlexLoads.ico";

/// Packs a square RGBA image as a Windows icon file with one 32-bit image.
pub fn ico_from_rgba(size: u32, rgba: &[u8]) -> Vec<u8> {
    let n = size as usize;
    if n == 0 || n > 255 || rgba.len() != n * n * 4 {
        return Vec::new();
    }
    let mask_row = (n + 31) / 32 * 4;
    let image_bytes = 40 + n * n * 4 + mask_row * n;
    let mut out = Vec::with_capacity(22 + image_bytes);
    // ICONDIR and its single ICONDIRENTRY.
    out.extend_from_slice(&[0, 0, 1, 0, 1, 0]);
    out.extend_from_slice(&[size as u8, size as u8, 0, 0, 1, 0, 32, 0]);
    out.extend_from_slice(&(image_bytes as u32).to_le_bytes());
    out.extend_from_slice(&22u32.to_le_bytes());
    // BITMAPINFOHEADER; the height counts the colour image and the mask.
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(size as i32).to_le_bytes());
    out.extend_from_slice(&(2 * size as i32).to_le_bytes());
    out.extend_from_slice(&[1, 0, 32, 0]);
    out.extend_from_slice(&[0u8; 24]);
    // Pixel rows bottom-up, blue first.
    for y in (0..n).rev() {
        for x in 0..n {
            let p = &rgba[(y * n + x) * 4..(y * n + x) * 4 + 4];
            out.extend_from_slice(&[p[2], p[1], p[0], p[3]]);
        }
    }
    // The 1-bit mask is unused when the image has an alpha channel.
    out.resize(out.len() + mask_row * n, 0);
    out
}

pub fn payload_size() -> u64 {
    FILES.iter().map(|f| f.1.len() as u64).sum()
}

pub fn default_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|| std::env::temp_dir());
    base.join("Programs").join(APP)
}

fn system_tool(name: &str) -> Command {
    let root = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    let mut c = Command::new(root.join("System32").join(name));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    c
}

fn reg_value(key: &str, value: &str) -> Option<String> {
    let out = system_tool("reg.exe").args(["query", key, "/v", value]).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    // "    Name    REG_SZ    data"
    text.lines().find_map(|l| l.trim().strip_prefix(value)).and_then(|rest| rest.trim().split_once("    ")).map(|(_, data)| data.trim().to_string())
}

/// Folder of an installation recorded in the registry, if its program file is still there.
pub fn existing_install() -> Option<PathBuf> {
    let dir = PathBuf::from(reg_value(REG_KEY, "InstallLocation")?);
    dir.join(MAIN_EXE).is_file().then_some(dir)
}

/// Version recorded by a previous installation in `dir`.
pub fn installed_version(dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(dir.join(MANIFEST)).ok()?;
    text.lines().find_map(|l| l.strip_prefix("version=")).map(|v| v.trim().to_string())
}

pub struct Check {
    pub name: &'static str,
    pub ok: bool,
    /// A failed required check stops the installation; the others are advice.
    pub required: bool,
    pub detail: String,
}

/// What FlexLoads needs from the machine. It has no runtime of its own to install, so this is
/// a check of Windows itself.
pub fn prerequisites() -> Vec<Check> {
    let mut out = Vec::new();
    out.push(Check { name: "Program files", ok: !FILES.is_empty(), required: true, detail: if FILES.is_empty() { "This installer was built without its payload and cannot install anything.".into() } else { format!("{} files, {:.1} MB, carried inside this installer", FILES.len(), payload_size() as f64 / 1.0e6) } });
    let build = reg_value(r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion", "CurrentBuildNumber").and_then(|b| b.parse::<u32>().ok());
    out.push(match build {
        Some(b) if b >= 17134 => Check { name: "Windows version", ok: true, required: true, detail: format!("64-bit Windows, build {}", b) },
        Some(b) => Check { name: "Windows version", ok: false, required: true, detail: format!("Build {} found; FlexLoads needs Windows 10 version 1803 (build 17134) or later.", b) },
        None => Check { name: "Windows version", ok: true, required: false, detail: "Could not read the Windows build number; continuing.".into() },
    });
    let root = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    let curl = root.join("System32").join("curl.exe").is_file();
    out.push(Check { name: "Update check", ok: curl, required: false, detail: if curl { "curl.exe is present; FlexLoads can look for new releases.".into() } else { "curl.exe is missing from Windows; FlexLoads will work, but cannot look for new releases.".into() } });
    out
}

/// A folder the installer may write to: absolute, and not the root of a drive.
pub fn check_dir(dir: &Path) -> Result<(), String> {
    use std::path::Component;
    if !dir.is_absolute() {
        return Err("Write the folder as a full path, for example C:\\Tools\\FlexLoads.".into());
    }
    if dir.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err("The folder must not contain '..'.".into());
    }
    if dir.components().filter(|c| matches!(c, Component::Normal(_))).count() == 0 {
        return Err("Choose a folder, not the root of a drive.".into());
    }
    Ok(())
}

/// Writes `data` to `path`, replacing an existing file. A program file that is still running
/// cannot be replaced, so that case is retried for a few seconds (an update starts the installer
/// while the workbench is closing).
fn write_file(path: &Path, data: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("Cannot create {}: {}", parent.display(), e))?;
    }
    let mut last = String::new();
    for attempt in 0..16 {
        match std::fs::write(path, data) {
            Ok(()) => return Ok(()),
            Err(e) => {
                last = e.to_string();
                let in_use = matches!(e.raw_os_error(), Some(32) | Some(5)) && path.is_file();
                if !in_use || attempt == 15 {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(500));
            }
        }
    }
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    Err(format!("Cannot write {} ({}). If FlexLoads is running, close it and try again.", name, last))
}

/// Creates a shortcut in one of the user's shell folders and returns its path. The shell's own
/// scripting object does the work, so the folder is right even when the desktop is redirected.
fn make_shortcut(folder: &str, target: &Path, dir: &Path) -> Result<PathBuf, String> {
    let script = "$f = [Environment]::GetFolderPath($env:FL_FOLDER); if (-not $f) { exit 3 }; $l = Join-Path $f 'FlexLoads.lnk'; $s = (New-Object -ComObject WScript.Shell).CreateShortcut($l); $s.TargetPath = $env:FL_TARGET; $s.WorkingDirectory = $env:FL_DIR; $s.Description = 'FlexLoads aeroelastic loads workbench'; $i = Join-Path $env:FL_DIR 'FlexLoads.ico'; if (Test-Path -LiteralPath $i) { $s.IconLocation = $i }; $s.Save(); [Console]::Out.Write($l)";
    let out = system_tool(r"WindowsPowerShell\v1.0\powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script])
        .env("FL_FOLDER", folder)
        .env("FL_TARGET", target)
        .env("FL_DIR", dir)
        .output()
        .map_err(|e| format!("Could not start PowerShell: {}", e))?;
    let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if out.status.success() && !path.is_empty() {
        Ok(PathBuf::from(path))
    } else {
        Err(format!("The {} shortcut could not be created.", folder.to_lowercase()))
    }
}

fn register(dir: &Path) -> Result<(), String> {
    let uninstall = format!("\"{}\" /uninstall", dir.join(UNINSTALLER).display());
    let size_kb = (payload_size() / 1024).to_string();
    let location = dir.display().to_string();
    let icon = if dir.join(ICON_FILE).is_file() { dir.join(ICON_FILE) } else { dir.join(MAIN_EXE) }.display().to_string();
    let values: [(&str, &str, &str); 9] = [
        ("DisplayName", "REG_SZ", APP),
        ("DisplayVersion", "REG_SZ", VERSION),
        ("Publisher", "REG_SZ", "FlexLoads project"),
        ("InstallLocation", "REG_SZ", &location),
        ("DisplayIcon", "REG_SZ", &icon),
        ("UninstallString", "REG_SZ", &uninstall),
        ("EstimatedSize", "REG_DWORD", &size_kb),
        ("NoModify", "REG_DWORD", "1"),
        ("NoRepair", "REG_DWORD", "1"),
    ];
    for (name, kind, data) in values {
        let ok = system_tool("reg.exe").args(["add", REG_KEY, "/v", name, "/t", kind, "/d", data, "/f"]).output().map(|o| o.status.success()).unwrap_or(false);
        if !ok {
            return Err("The entry under Installed apps could not be written.".into());
        }
    }
    Ok(())
}

/// Installs the payload. Returns remarks about optional steps that did not work; the program
/// itself is installed whenever the result is `Ok`.
pub fn install(opt: &Options, progress: &dyn Fn(f32, &str)) -> Result<Vec<String>, String> {
    check_dir(&opt.dir)?;
    if let Some(c) = prerequisites().iter().find(|c| c.required && !c.ok) {
        return Err(c.detail.clone());
    }
    let dir = &opt.dir;
    std::fs::create_dir_all(dir).map_err(|e| format!("Cannot create {}: {}", dir.display(), e))?;
    let mut manifest = format!("version={}\n", VERSION);
    // Files of an earlier version that this one no longer ships are removed afterwards.
    let old: Vec<String> = std::fs::read_to_string(dir.join(MANIFEST)).map(|t| t.lines().filter_map(|l| l.strip_prefix("file=")).map(str::to_string).collect()).unwrap_or_default();

    let total = FILES.len().max(1) as f32;
    for (k, (rel, data)) in FILES.iter().enumerate() {
        progress(0.05 + 0.75 * k as f32 / total, &format!("Copying {}", rel));
        write_file(&dir.join(rel), data)?;
        manifest.push_str(&format!("file={}\n", rel));
    }
    if !opt.icon.is_empty() {
        write_file(&dir.join(ICON_FILE), &opt.icon)?;
        manifest.push_str(&format!("file={}\n", ICON_FILE));
    }
    let kept = |r: &str| FILES.iter().any(|f| f.0 == r) || r == UNINSTALLER || (r == ICON_FILE && !opt.icon.is_empty());
    for rel in old.iter().filter(|r| !kept(r.as_str())) {
        if safe_relative(rel) {
            let _ = std::fs::remove_file(dir.join(rel));
        }
    }

    // The payload normally carries a small uninstaller (this program built without a payload).
    // If it does not, this program serves as its own uninstaller.
    if !FILES.iter().any(|f| f.0 == UNINSTALLER) {
        progress(0.82, "Writing the uninstaller");
        let me = std::env::current_exe().map_err(|e| e.to_string())?;
        let target = dir.join(UNINSTALLER);
        if !same_file(&me, &target) {
            let bytes = std::fs::read(&me).map_err(|e| format!("Cannot read the installer itself: {}", e))?;
            write_file(&target, &bytes)?;
        }
        manifest.push_str(&format!("file={}\n", UNINSTALLER));
    }

    let mut remarks = Vec::new();
    progress(0.88, "Creating shortcuts");
    for (wanted, folder) in [(opt.start_menu, "Programs"), (opt.desktop, "Desktop")] {
        if wanted {
            match make_shortcut(folder, &dir.join(MAIN_EXE), dir) {
                Ok(p) => manifest.push_str(&format!("shortcut={}\n", p.display())),
                Err(e) => remarks.push(e),
            }
        }
    }
    if opt.register {
        progress(0.94, "Registering with Windows");
        match register(dir) {
            Ok(()) => manifest.push_str("registry=1\n"),
            Err(e) => remarks.push(e),
        }
    }
    std::fs::write(dir.join(MANIFEST), manifest).map_err(|e| format!("Cannot write the installation manifest: {}", e))?;
    progress(1.0, "Done");
    Ok(remarks)
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(x), Ok(y)) => x == y,
        _ => false,
    }
}

/// A manifest entry that stays inside the installation folder.
fn safe_relative(rel: &str) -> bool {
    use std::path::Component;
    let p = Path::new(rel);
    !rel.is_empty() && p.components().all(|c| matches!(c, Component::Normal(_)))
}

/// Removes a file, waiting a little if it is still in use (the uninstaller that started this
/// process from inside the installation needs a moment to end).
fn remove_patiently(path: &Path) -> std::io::Result<()> {
    let mut result = std::fs::remove_file(path);
    for _ in 0..12 {
        if result.is_ok() || !path.exists() {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(300));
        result = std::fs::remove_file(path);
    }
    result
}

/// Removes an installation: the files its manifest lists, the shortcuts it made and its
/// registry entry. Settings are kept unless `remove_settings` is set; projects are never touched.
pub fn uninstall(dir: &Path, remove_settings: bool, progress: &dyn Fn(f32, &str)) -> Result<Vec<String>, String> {
    let text = std::fs::read_to_string(dir.join(MANIFEST)).map_err(|_| format!("No FlexLoads installation was found in {}.", dir.display()))?;
    let mut remarks = Vec::new();
    let mut folders: Vec<PathBuf> = Vec::new();
    let lines: Vec<&str> = text.lines().collect();
    for (k, line) in lines.iter().enumerate() {
        progress(0.05 + 0.8 * k as f32 / lines.len().max(1) as f32, "Removing files");
        if let Some(rel) = line.strip_prefix("file=") {
            if !safe_relative(rel) {
                continue;
            }
            let path = dir.join(rel);
            if path.is_file() {
                if let Err(e) = remove_patiently(&path) {
                    remarks.push(format!("{} could not be removed ({}). Close FlexLoads and delete it by hand.", rel, e));
                }
            }
            let mut parent = path.parent();
            while let Some(p) = parent {
                if p == dir || !p.starts_with(dir) {
                    break;
                }
                if !folders.iter().any(|f| f == p) {
                    folders.push(p.to_path_buf());
                }
                parent = p.parent();
            }
        } else if let Some(link) = line.strip_prefix("shortcut=") {
            let p = Path::new(link);
            // Only ever a shortcut of ours.
            if p.file_name().map(|n| n.eq_ignore_ascii_case("FlexLoads.lnk")).unwrap_or(false) && p.is_file() {
                let _ = std::fs::remove_file(p);
            }
        } else if *line == "registry=1" {
            let _ = system_tool("reg.exe").args(["delete", REG_KEY, "/f"]).output();
        }
    }
    let _ = std::fs::remove_file(dir.join(MANIFEST));
    // Deepest folders first; a folder that still holds something of the user's stays.
    folders.sort_by_key(|f| std::cmp::Reverse(f.components().count()));
    for f in folders {
        let _ = std::fs::remove_dir(f);
    }
    let _ = std::fs::remove_dir(dir);
    if remove_settings {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            let s = PathBuf::from(appdata).join(APP);
            let _ = std::fs::remove_file(s.join("settings.json"));
            let _ = std::fs::remove_dir(s);
        }
    }
    progress(1.0, "Done");
    Ok(remarks)
}

/// The uninstaller cannot delete itself while it runs from the installation folder. It copies
/// itself to the temporary folder and continues from there; returns `true` when that copy was
/// started and this process should end.
pub fn relaunch_from_temp(dir: &Path, extra: &[&str]) -> bool {
    let Ok(me) = std::env::current_exe() else { return false };
    if !me.starts_with(dir) {
        return false;
    }
    let copy = std::env::temp_dir().join(format!("FlexLoads-uninstall-{}.exe", std::process::id()));
    if std::fs::copy(&me, &copy).is_err() {
        return false;
    }
    // The folder goes last: everything after /D= belongs to the path.
    let mut c = Command::new(&copy);
    c.arg("/uninstall").arg("/cleanup").args(extra).arg(format!("/D={}", dir.display()));
    c.spawn().is_ok()
}

/// Deletes this (temporary) executable shortly after the process has ended.
pub fn delete_self_later() {
    if let Ok(me) = std::env::current_exe() {
        if me.starts_with(std::env::temp_dir()) {
            // cmd.exe has its own quoting rules, so the command line is passed as written. The
            // path travels in an environment variable and never becomes part of the command.
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                let _ = system_tool("cmd.exe").raw_arg("/d /c \"ping -n 3 127.0.0.1 >nul & del \"%FL_SELF%\"\"").env("FL_SELF", &me).spawn();
            }
        }
    }
}

pub fn launch(dir: &Path) -> Result<(), String> {
    Command::new(dir.join(MAIN_EXE)).current_dir(dir).spawn().map(|_| ()).map_err(|e| format!("Could not start FlexLoads: {}", e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn install_folders_are_checked() {
        assert!(check_dir(Path::new(r"C:\Tools\FlexLoads")).is_ok());
        assert!(check_dir(Path::new(r"C:\")).is_err());
        assert!(check_dir(Path::new(r"Tools\FlexLoads")).is_err());
        assert!(check_dir(Path::new(r"C:\Tools\..\Windows")).is_err());
    }

    #[test]
    fn icon_file_layout() {
        let rgba: Vec<u8> = (0..4 * 4 * 4).map(|i| i as u8).collect();
        let ico = ico_from_rgba(4, &rgba);
        assert_eq!(ico.len(), 22 + 40 + 64 + 16);
        assert_eq!(&ico[..6], &[0, 0, 1, 0, 1, 0]);
        // First stored pixel is the bottom-left one, as blue, green, red, alpha.
        assert_eq!(&ico[62..66], &[rgba[50], rgba[49], rgba[48], rgba[51]]);
        assert!(ico_from_rgba(4, &rgba[1..]).is_empty());
    }

    #[test]
    fn manifest_entries_stay_inside_the_folder() {
        assert!(safe_relative("FlexLoads.exe") && safe_relative("docs/index.html"));
        assert!(!safe_relative("../other.txt") && !safe_relative(r"C:\Windows\x") && !safe_relative("") && !safe_relative("/abs"));
    }
}
