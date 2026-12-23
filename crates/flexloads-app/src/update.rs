//! Update check against the project's GitHub Releases.
//!
//! The check asks the public GitHub API for the latest release of `owner/name` and compares its
//! tag with this build. Nothing is downloaded until the user asks for it, and the reply is
//! treated as untrusted: links must point into the configured repository.
//!
//! Network access goes through the `curl.exe` that ships with Windows, so the workbench carries
//! no TLS library of its own.

use crate::app::App;
use crate::theme::{self, icon};
use eframe::egui::{self, Align2, RichText};
use flexloads_core::envelope::Severity;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{channel, Receiver};
use std::time::Duration;

pub const DEFAULT_REPO: &str = "BennyGodwinM/FlexLoads";

#[derive(Clone, Debug, PartialEq)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    pub url: String,
    pub notes: String,
    pub published: String,
    pub installer: Option<Asset>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum UpdateStatus {
    Idle,
    Checking,
    UpToDate(Release),
    Available(Release),
    NoReleases,
    Failed(String),
    Downloading(Release),
    Downloaded(Release, PathBuf),
}

pub struct UpdateState {
    pub repo: String,
    pub repo_edit: String,
    pub check_on_start: bool,
    pub status: UpdateStatus,
    pub show: bool,
    rx: Option<Receiver<UpdateStatus>>,
    started: bool,
    announced: bool,
}

impl Default for UpdateState {
    fn default() -> Self {
        let saved = crate::settings::Settings::load();
        UpdateState { repo: saved.update_repo.clone(), repo_edit: saved.update_repo, check_on_start: saved.check_on_start, status: UpdateStatus::Idle, show: false, rx: None, started: false, announced: false }
    }
}

/// `owner/name` in GitHub's character set. Anything else never reaches a command line or a URL.
pub fn valid_repo(r: &str) -> bool {
    let ok = |s: &str| !s.is_empty() && s.len() <= 100 && !s.starts_with('.') && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    match r.split_once('/') {
        Some((owner, name)) => ok(owner) && ok(name),
        None => false,
    }
}

/// `v1.2.3`, `1.2` or `1.2.3-beta` as a comparable triple.
pub fn parse_version(s: &str) -> Option<(u64, u64, u64)> {
    let s = s.trim().trim_start_matches(['v', 'V']);
    let mut parts = s.split('.').map(|p| p.chars().take_while(|c| c.is_ascii_digit()).collect::<String>());
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
    let patch = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
    Some((major, minor, patch))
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

fn plain_url(u: &str) -> bool {
    u.len() < 400 && u.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, ':' | '/' | '.' | '-' | '_' | '+' | '%'))
}

fn starts_with_ci(s: &str, prefix: &str) -> bool {
    s.len() >= prefix.len() && s[..prefix.len()].eq_ignore_ascii_case(prefix)
}

/// Asks GitHub for the latest release of `repo`. Runs on a worker thread.
pub fn fetch_latest(repo: &str, current: &str) -> UpdateStatus {
    if !valid_repo(repo) {
        return UpdateStatus::Failed("The release source must be written as owner/repository.".into());
    }
    let url = format!("https://api.github.com/repos/{}/releases/latest", repo);
    let out = system_tool("curl.exe")
        .args(["-sS", "-L", "--max-time", "20", "--proto", "=https", "-H", "Accept: application/vnd.github+json", "-H", "X-GitHub-Api-Version: 2022-11-28", "-A", "FlexLoads-update-check", "-w", "\n%{http_code}"])
        .arg(&url)
        .output();
    let out = match out {
        Ok(o) => o,
        Err(e) => return UpdateStatus::Failed(format!("Could not start curl.exe: {}", e)),
    };
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    let (body, code) = text.rsplit_once('\n').unwrap_or((text.as_str(), ""));
    match code.trim() {
        "200" => {}
        "404" => return UpdateStatus::NoReleases,
        "403" | "429" => return UpdateStatus::Failed("GitHub is limiting requests from this network at the moment. Try again later.".into()),
        "" | "000" => {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return UpdateStatus::Failed(if err.is_empty() { "No answer from GitHub. Check the network connection.".into() } else { format!("No answer from GitHub ({}).", err) });
        }
        other => return UpdateStatus::Failed(format!("GitHub answered with status {}.", other)),
    }
    let v: serde_json::Value = match serde_json::from_str(body) {
        Ok(v) => v,
        Err(_) => return UpdateStatus::Failed("The answer from GitHub could not be read.".into()),
    };
    let tag = v.get("tag_name").and_then(|x| x.as_str()).unwrap_or("");
    let Some(latest) = parse_version(tag) else {
        return UpdateStatus::Failed(format!("The latest release is tagged '{}', which is not a version number.", tag.chars().take(40).collect::<String>()));
    };
    let home = format!("https://github.com/{}/", repo);
    let page = v.get("html_url").and_then(|x| x.as_str()).filter(|u| starts_with_ci(u, &home) && plain_url(u)).map(str::to_string).unwrap_or_else(|| format!("{}releases", home));
    let download = format!("{}releases/download/", home);
    let installer = v.get("assets").and_then(|a| a.as_array()).and_then(|list| {
        list.iter().find_map(|a| {
            let name = a.get("name")?.as_str()?;
            let url = a.get("browser_download_url")?.as_str()?;
            let lower = name.to_ascii_lowercase();
            let safe_name = name.len() < 120 && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
            if lower.ends_with(".exe") && lower.contains("setup") && safe_name && starts_with_ci(url, &download) && plain_url(url) {
                Some(Asset { name: name.to_string(), url: url.to_string(), size: a.get("size").and_then(|s| s.as_u64()).unwrap_or(0) })
            } else {
                None
            }
        })
    });
    let release = Release {
        version: format!("{}.{}.{}", latest.0, latest.1, latest.2),
        url: page,
        notes: v.get("body").and_then(|x| x.as_str()).unwrap_or("").chars().take(4000).collect(),
        published: v.get("published_at").and_then(|x| x.as_str()).unwrap_or("").chars().take(10).collect(),
        installer,
    };
    if Some(latest) > parse_version(current) {
        UpdateStatus::Available(release)
    } else {
        UpdateStatus::UpToDate(release)
    }
}

/// Where downloaded installers are kept.
fn download_dir() -> PathBuf {
    std::env::temp_dir().join("FlexLoads-update")
}

/// The names among `names` that are `FlexLoads-<version>-setup.exe` for a version no newer than
/// `current`.
fn stale_installers(names: &[String], current: &str) -> Vec<String> {
    let Some(current) = parse_version(current) else {
        return Vec::new();
    };
    let stale = |name: &str| {
        let version = name.strip_prefix("FlexLoads-").and_then(|n| n.strip_suffix("-setup.exe"));
        version.filter(|v| v.chars().all(|c| c.is_ascii_digit() || c == '.')).and_then(parse_version).is_some_and(|v| v <= current)
    };
    names.iter().filter(|n| stale(n)).cloned().collect()
}

/// Deletes the stale installers in `dir` and returns how many could not be deleted.
fn remove_stale(dir: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let names: Vec<String> = entries.flatten().filter_map(|e| e.file_name().into_string().ok()).collect();
    stale_installers(&names, flexloads_core::VERSION).into_iter().filter(|name| std::fs::remove_file(dir.join(name)).is_err()).count()
}

/// Waits, then calls `attempt`, until it reports nothing left or `attempts` calls have been made.
fn retry(attempts: u32, mut attempt: impl FnMut() -> usize, mut wait: impl FnMut()) {
    for _ in 0..attempts {
        wait();
        if attempt() == 0 {
            return;
        }
    }
}

/// Removes installers left over from earlier updates. Right after an update the installer that
/// started this process is still running, and Windows will not delete the exe of a running
/// program, so anything left is retried in the background for about 30 seconds. Failures are
/// ignored: the next start tries again.
pub fn clean_downloads() {
    let dir = download_dir();
    if remove_stale(&dir) == 0 {
        return;
    }
    // `thread::spawn` panics if no thread can be created; the builder returns an error instead.
    let _ = std::thread::Builder::new().spawn(move || retry(15, || remove_stale(&dir), || std::thread::sleep(Duration::from_secs(2))));
}

fn download(release: Release) -> UpdateStatus {
    let Some(asset) = release.installer.clone() else {
        return UpdateStatus::Failed("This release has no installer attached.".into());
    };
    let dir = download_dir();
    if let Err(e) = std::fs::create_dir_all(&dir) {
        return UpdateStatus::Failed(format!("Cannot create {}: {}", dir.display(), e));
    }
    let path = dir.join(&asset.name);
    let _ = std::fs::remove_file(&path);
    let out = system_tool("curl.exe").args(["-sS", "-L", "--fail", "--max-time", "900", "--proto", "=https", "-A", "FlexLoads-update-check", "-o"]).arg(&path).arg(&asset.url).output();
    match out {
        Ok(o) if o.status.success() => {
            let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            if size == 0 || (asset.size > 0 && size != asset.size) {
                let _ = std::fs::remove_file(&path);
                return UpdateStatus::Failed(format!("The download is incomplete ({} of {} bytes).", size, asset.size));
            }
            UpdateStatus::Downloaded(release, path)
        }
        Ok(o) => UpdateStatus::Failed(format!("Download failed: {}", String::from_utf8_lossy(&o.stderr).trim())),
        Err(e) => UpdateStatus::Failed(format!("Could not start curl.exe: {}", e)),
    }
}

fn open_url(url: &str) {
    if plain_url(url) && url.starts_with("https://") {
        let _ = system_tool("rundll32.exe").args(["url.dll,FileProtocolHandler", url]).spawn();
    }
}

impl UpdateState {
    fn save(&self) {
        let mut s = crate::settings::Settings::load();
        s.update_repo = self.repo.clone();
        s.check_on_start = self.check_on_start;
        s.save();
    }

    pub fn start_check(&mut self, ctx: &egui::Context) {
        if self.rx.is_some() {
            return;
        }
        let (tx, rx) = channel();
        let repo = self.repo.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(fetch_latest(&repo, flexloads_core::VERSION));
            ctx.request_repaint();
        });
        self.rx = Some(rx);
        self.status = UpdateStatus::Checking;
    }

    fn start_download(&mut self, release: Release, ctx: &egui::Context) {
        if self.rx.is_some() {
            return;
        }
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        let job = release.clone();
        std::thread::spawn(move || {
            let _ = tx.send(download(job));
            ctx.request_repaint();
        });
        self.rx = Some(rx);
        self.status = UpdateStatus::Downloading(release);
    }

    /// Version of a newer release, once one has been found.
    pub fn available(&self) -> Option<&str> {
        match &self.status {
            UpdateStatus::Available(r) | UpdateStatus::Downloading(r) | UpdateStatus::Downloaded(r, _) => Some(&r.version),
            _ => None,
        }
    }
}

impl App {
    /// Called every frame: starts the check at launch and collects worker results.
    pub fn poll_update(&mut self, ctx: &egui::Context) {
        if !self.update.started {
            self.update.started = true;
            if self.update.check_on_start && self.script.is_none() {
                self.update.start_check(ctx);
            }
        }
        let done = self.update.rx.as_ref().and_then(|rx| rx.try_recv().ok());
        if let Some(status) = done {
            self.update.rx = None;
            self.update.status = status;
            if let (UpdateStatus::Available(r), false) = (&self.update.status, self.update.announced) {
                self.update.announced = true;
                let text = format!("FlexLoads {} is available (this is {}). Open Learn > Check for Updates to install it.", r.version, flexloads_core::VERSION);
                self.log(Severity::Info, text);
            }
        }
    }

    pub fn update_dialog(&mut self, ctx: &egui::Context) {
        if !self.update.show {
            return;
        }
        let th = self.th;
        let mut open = true;
        let mut check = false;
        let mut fetch: Option<Release> = None;
        let mut run: Option<PathBuf> = None;
        egui::Window::new("Check for Updates").open(&mut open).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
            ui.set_width(500.0);
            ui.label(RichText::new(format!("This is FlexLoads {}", flexloads_core::VERSION)).font(theme::bold(15.0)));
            ui.add_space(6.0);
            let busy = self.update.rx.is_some();
            match self.update.status.clone() {
                UpdateStatus::Idle => {
                    ui.label(RichText::new("Not checked yet.").color(th.muted));
                }
                UpdateStatus::Checking => {
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new().size(14.0));
                        ui.label(format!("Asking GitHub for the latest release of {} ...", self.update.repo));
                    });
                }
                UpdateStatus::UpToDate(r) => {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(icon::OK).font(theme::icon_font(15.0)).color(th.ok));
                        ui.label(format!("You have the latest version. The newest release is {}{}.", r.version, if r.published.is_empty() { String::new() } else { format!(", published {}", r.published) }));
                    });
                }
                UpdateStatus::NoReleases => {
                    ui.horizontal_top(|ui| {
                        ui.label(RichText::new(icon::INFO).font(theme::icon_font(15.0)).color(th.info));
                        ui.add(egui::Label::new(format!("No published release was found for {}. Either nothing has been released yet, or the repository is private: the check uses GitHub without signing in, so it only sees public releases.", self.update.repo)).wrap());
                    });
                }
                UpdateStatus::Failed(e) => {
                    ui.horizontal_top(|ui| {
                        ui.label(RichText::new(icon::WARNING).font(theme::icon_font(15.0)).color(th.warn));
                        ui.add(egui::Label::new(e).wrap());
                    });
                }
                UpdateStatus::Available(r) | UpdateStatus::Downloading(r) | UpdateStatus::Downloaded(r, _) => {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(icon::IMPORT).font(theme::icon_font(15.0)).color(th.accent));
                        ui.label(RichText::new(format!("FlexLoads {} is available{}", r.version, if r.published.is_empty() { String::new() } else { format!("  (published {})", r.published) })).font(theme::bold(13.5)));
                    });
                    if !r.notes.trim().is_empty() {
                        ui.add_space(4.0);
                        ui.label(RichText::new("What is new").color(th.muted).size(12.0));
                        egui::Frame::none().fill(th.panel_alt).stroke(egui::Stroke::new(1.0_f32, th.border)).inner_margin(egui::Margin::same(8.0)).show(ui, |ui| {
                            egui::ScrollArea::vertical().max_height(170.0).auto_shrink([false, true]).show(ui, |ui| {
                                ui.add(egui::Label::new(RichText::new(r.notes.trim()).size(12.5)).wrap());
                            });
                        });
                    }
                    ui.add_space(6.0);
                    match &self.update.status {
                        UpdateStatus::Downloading(_) => {
                            ui.horizontal(|ui| {
                                ui.add(egui::Spinner::new().size(14.0));
                                ui.label("Downloading the installer ...");
                            });
                        }
                        UpdateStatus::Downloaded(_, path) => {
                            ui.label(RichText::new(format!("Installer saved to {}", path.display())).color(th.muted).size(12.0));
                            ui.horizontal(|ui| {
                                if ui.button(format!("{}   Run installer and close FlexLoads", icon::PLAY)).clicked() {
                                    run = Some(path.clone());
                                }
                                if ui.button("Release page").clicked() {
                                    open_url(&r.url);
                                }
                            });
                            if self.dirty {
                                ui.label(RichText::new("The project has unsaved changes: save it first.").color(th.warn).size(12.0));
                            }
                        }
                        _ => {
                            ui.horizontal(|ui| {
                                if let Some(a) = &r.installer {
                                    if ui.button(format!("{}   Download installer ({:.1} MB)", icon::IMPORT, a.size as f64 / 1.0e6)).clicked() {
                                        fetch = Some(r.clone());
                                    }
                                } else {
                                    ui.label(RichText::new("No installer is attached to this release.").color(th.muted));
                                }
                                if ui.button("Release page").clicked() {
                                    open_url(&r.url);
                                }
                            });
                        }
                    }
                }
            }
            ui.add_space(8.0);
            ui.separator();
            ui.horizontal(|ui| {
                ui.label("Release source");
                ui.add(egui::TextEdit::singleline(&mut self.update.repo_edit).desired_width(230.0).hint_text("owner/repository")).on_hover_text("GitHub repository whose Releases are checked");
                let valid = valid_repo(self.update.repo_edit.trim());
                if ui.add_enabled(valid && self.update.repo_edit.trim() != self.update.repo, egui::Button::new("Apply")).clicked() {
                    self.update.repo = self.update.repo_edit.trim().to_string();
                    self.update.status = UpdateStatus::Idle;
                    self.update.save();
                }
                if !valid {
                    ui.label(RichText::new("write it as owner/repository").color(th.warn).size(12.0));
                }
            });
            ui.horizontal(|ui| {
                if ui.checkbox(&mut self.update.check_on_start, "Check when FlexLoads starts").changed() {
                    self.update.save();
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add_enabled(!busy, egui::Button::new(format!("{}   Check now", icon::ROTATE))).clicked() {
                        check = true;
                    }
                });
            });
            ui.label(RichText::new("The check sends only the repository name to api.github.com. Nothing is downloaded or installed until you ask for it.").color(th.muted).size(11.5));
        });
        self.update.show = open;
        if check {
            self.update.start_check(ctx);
        }
        if let Some(r) = fetch {
            self.update.start_download(r, ctx);
        }
        if let Some(path) = run {
            if self.dirty {
                self.log(Severity::Warning, "Save the project before running the installer.".into());
            } else {
                match Command::new(&path).spawn() {
                    Ok(_) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                    Err(e) => self.log(Severity::Error, format!("Could not start the installer: {}", e)),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare() {
        assert_eq!(parse_version("v1.2.3"), Some((1, 2, 3)));
        assert_eq!(parse_version("1.4"), Some((1, 4, 0)));
        assert_eq!(parse_version("v2.0.1-beta"), Some((2, 0, 1)));
        assert!(parse_version("v1.10.0") > parse_version("v1.9.9"));
        assert_eq!(parse_version("latest"), None);
    }

    #[test]
    fn only_old_installers_are_removed() {
        let names: Vec<String> = [
            "FlexLoads-0.9.0-setup.exe",
            "FlexLoads-1.2.0-setup.exe",
            "FlexLoads-1.2.1-setup.exe",
            "FlexLoads-1.10.0-setup.exe",
            "FlexLoads--setup.exe",
            "FlexLoads-1.0.0-beta-setup.exe",
            "FlexLoads-1.0.0-setup.exe.part",
            "Other-1.0.0-setup.exe",
            "notes.txt",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        assert_eq!(stale_installers(&names, "1.2.0"), ["FlexLoads-0.9.0-setup.exe", "FlexLoads-1.2.0-setup.exe"]);
    }

    #[test]
    fn retries_stop_on_success_or_at_the_limit() {
        let run = |succeeds_on: u32| {
            let (mut tries, mut waits) = (0, 0);
            retry(
                5,
                || {
                    tries += 1;
                    usize::from(tries < succeeds_on)
                },
                || waits += 1,
            );
            (tries, waits)
        };
        assert_eq!(run(3), (3, 3));
        assert_eq!(run(u32::MAX), (5, 5));
    }

    #[test]
    fn repo_names_are_restricted() {
        assert!(valid_repo("BennyGodwinM/FlexLoads"));
        assert!(!valid_repo("FlexLoads"));
        assert!(!valid_repo("a/b/c"));
        assert!(!valid_repo("owner/name --output x"));
        assert!(!valid_repo("../etc"));
    }
}
