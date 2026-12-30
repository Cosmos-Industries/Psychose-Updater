//! Neue Versionen des Updaters. App und Server-Programm holen sie aus den Releases dieses Projekts auf GitHub.
//! Zusätzlich kann der Admin die App neben dem Modpack verteilen, dann mit seinem Schlüssel unterschrieben.
use crate::{http, launchers::Dirs, location::Location, releases, sign, step::{Progress, Step}, util::*};
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, io::Write, path::{Path, PathBuf}};

pub const INDEX: &str = "app.json";
const MAX: u64 = 400 << 20;
const PROJECT: &str = "https://api.github.com/repos/Cosmos-Industries/Psychose-Updater/releases?per_page=30";

/// Liste der Releases. Die Variable ist für Tests und eigene Kopien des Projekts.
pub fn project() -> String {
    std::env::var("PSYCHOSE_PROJEKT").unwrap_or_else(|_| PROJECT.into())
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AppRelease {
    pub format: u32,
    /// Version der App. Der Name des Feldes unterscheidet die Datei von `latest.json`.
    pub app: String,
    pub time: u64,
    /// "windows", "linux" und "deb"
    pub files: BTreeMap<String, AppFile>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AppFile {
    /// Pfad am Speicherort des Modpacks oder bei Releases die ganze Adresse
    pub path: String,
    pub sha256: String,
    pub size: u64,
}

fn parts(v: &str) -> Option<Vec<u64>> {
    let p: Vec<u64> = v.split('.').map(|x| x.parse().ok()).collect::<Option<_>>()?;
    (p.len() == 3).then_some(p)
}

pub fn newer(a: &str, than: &str) -> bool {
    matches!((parts(a), parts(than)), (Some(a), Some(b)) if a > b)
}

pub fn open(raw: &[u8], keys: &[String]) -> Result<AppRelease> {
    let r: AppRelease = serde_json::from_str(&sign::verify(raw, keys)?).context("app.json ist ungültig")?;
    if r.format != 1 || parts(&r.app).is_none() {
        bail!("app.json hat ein unbekanntes Format");
    }
    for f in r.files.values() {
        safe_rel(&f.path)?;
        if !f.path.starts_with("app/") || f.size > MAX {
            bail!("app.json enthält eine unerlaubte Datei");
        }
    }
    Ok(r)
}

/// Veröffentlichte Version der App, falls es eine gibt
pub fn latest(from: &Location, keys: &[String]) -> Result<Option<AppRelease>> {
    http::get_opt(&from.url(INDEX), &[], 1 << 20)?.map(|raw| open(&raw, keys)).transpose()
}

/// Neueste Version aus den Releases des Projekts. `None`: Es gibt keine, oder das Projekt ist nicht öffentlich.
fn released(list: &str, tag: &str, kind: impl Fn(&str) -> Option<&'static str>) -> Result<Option<AppRelease>> {
    if list.is_empty() {
        return Ok(None);
    }
    let Some(raw) = http::get_opt(list, &[], 16 << 20)? else { return Ok(None) };
    let mut best: Option<AppRelease> = None;
    for r in releases::parse(&raw)?.into_iter().filter(|r| !r.draft) {
        let Some(v) = r.tag_name.strip_prefix(tag).map(|v| v.split('-').next().unwrap_or(v).to_string()).filter(|v| parts(v).is_some()) else { continue };
        let files: BTreeMap<String, AppFile> = r.assets.into_iter().filter_map(|a| {
            let sha256 = a.digest?.strip_prefix("sha256:")?.to_ascii_lowercase();
            let ok = sha256.len() == 64 && sha256.chars().all(|c| c.is_ascii_hexdigit()) && a.size <= MAX;
            ok.then_some((kind(&a.name)?.to_string(), AppFile { path: a.browser_download_url, sha256, size: a.size }))
        }).collect();
        // Während GitHub noch baut, hat das Release keine Dateien
        if !files.is_empty() && best.as_ref().is_none_or(|b| newer(&v, &b.app)) {
            best = Some(AppRelease { format: 1, app: v, time: 0, files });
        }
    }
    Ok(best)
}

/// Neueste Version der App, egal auf welchem Weg sie verteilt wurde
pub fn newest(list: &str, from: &Location, keys: &[String]) -> Result<Option<AppRelease>> {
    let kind = |n: &str| if n.ends_with(".deb") { Some("deb") } else { package(n).map(|p| p.0) };
    match (released(list, "client-v", kind), latest(from, keys)) {
        (Ok(Some(a)), Ok(Some(b))) => Ok(Some(if newer(&b.app, &a.app) { b } else { a })),
        (Ok(Some(a)), _) => Ok(Some(a)),
        (Err(e), Ok(None)) => Err(e),
        (_, b) => b,
    }
}

pub fn address(from: &Location, f: &AppFile) -> String {
    // In unterschriebenen Dateien sind nur Pfade erlaubt, siehe `open`
    if f.path.contains("://") { f.path.clone() } else { from.url(&f.path) }
}

/// Erneuert das Programm auf dem Server. Liefert die neue Version, danach muss es neu gestartet werden.
pub fn server(list: &str, exe: &Path, have: &str) -> Result<Option<String>> {
    let old = exe.with_extension("alt");
    let _ = fs::remove_file(&old);
    let kind = |n: &str| match n {
        "psychose-server-linux-x64" => Some("linux"),
        "psychose-server-windows-x64.exe" => Some("windows"),
        _ => None,
    };
    let os = if cfg!(windows) { "windows" } else { "linux" };
    let Some(r) = released(list, "server-v", kind)?.filter(|r| newer(&r.app, have)) else { return Ok(None) };
    let Some(f) = r.files.get(os) else { return Ok(None) };
    let tmp = exe.with_file_name(format!("psychose-{}.tmp{}", random_hex(4)?, std::env::consts::EXE_SUFFIX));
    let run = || -> Result<()> {
        let mut w = fs::File::create(&tmp).context("Neben dem Programm darf nicht geschrieben werden")?;
        std::io::copy(&mut std::io::Read::take(http::open(&f.path)?, f.size + 1), &mut w)?;
        w.sync_all()?;
        drop(w);
        if !check(&tmp, f) {
            bail!("Die neue Version kam beschädigt an");
        }
        #[cfg(unix)]
        fs::set_permissions(&tmp, std::os::unix::fs::PermissionsExt::from_mode(0o755))?;
        // Erst tauschen, wenn sie auf diesem System auch startet
        let out = std::process::Command::new(&tmp).arg("--version").output().context("Die neue Version startet hier nicht")?;
        if !out.status.success() || !String::from_utf8_lossy(&out.stdout).trim().ends_with(&r.app) {
            bail!("Die neue Version startet hier nicht");
        }
        if cfg!(windows) {
            fs::rename(exe, &old)?; // ein laufendes Programm lässt sich dort umbenennen, aber nicht ersetzen
        }
        if let Err(e) = fs::rename(&tmp, exe) {
            if cfg!(windows) {
                let _ = fs::rename(&old, exe);
            }
            return Err(e.into());
        }
        Ok(())
    };
    let res = run();
    if res.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    res.map(|()| Some(r.app.clone()))
}

/// System und Version aus dem Namen, den der Build vergibt: `Psychose Updater_0.2.0_x64-setup.exe`
fn package(name: &str) -> Option<(&'static str, &str)> {
    let (os, rest) = if let Some(r) = name.strip_suffix("-setup.exe") { ("windows", r) } else { ("linux", name.strip_suffix(".AppImage")?) };
    rest.split(['_', '-', ' ']).find(|p| parts(p).is_some()).map(|v| (os, v))
}

type Files = Vec<(String, Vec<u8>)>;

/// Bereitet gebaute Pakete zum Hochladen vor.
pub fn prepare(list: &[PathBuf], before: Option<&AppRelease>, time: u64) -> Result<(AppRelease, Files)> {
    let mut r = AppRelease { format: 1, app: String::new(), time, files: BTreeMap::new() };
    let mut out = Vec::new();
    let id = random_hex(4)?;
    for p in list {
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or_default();
        let (os, v) = package(name).with_context(|| format!("„{name}“ ist kein Paket der App. Gebraucht werden die Dateien -setup.exe und .AppImage vom Build."))?;
        if !r.app.is_empty() && r.app != v {
            bail!("Die Dateien gehören zu verschiedenen Versionen ({} und {v})", r.app);
        }
        r.app = v.into();
        let data = fs::read(p).with_context(|| format!("{name} lesen"))?;
        let magic: &[u8] = if os == "windows" { b"MZ" } else { b"\x7fELF" };
        if !data.starts_with(magic) {
            bail!("„{name}“ ist beschädigt oder keine Programmdatei");
        }
        let path = format!("app/{v}-{id}/{}", if os == "windows" { format!("Psychose-Updater-{v}-setup.exe") } else { format!("Psychose-Updater-{v}.AppImage") });
        if r.files.insert(os.into(), AppFile { path: path.clone(), sha256: sha256(&data), size: data.len() as u64 }).is_some() {
            bail!("Bitte je System nur eine Datei auswählen");
        }
        out.push((path, data));
    }
    if out.is_empty() {
        bail!("Es wurde keine Datei ausgewählt");
    }
    if let Some(b) = before
        && !newer(&r.app, &b.app)
    {
        bail!("Version {} ist nicht neuer als die veröffentlichte {}", r.app, b.app);
    }
    Ok((r, out))
}

/// Lädt das Paket und prüft es. Ist es schon da, passiert nichts.
pub fn fetch(dirs: &Dirs, from: &Location, f: &AppFile, progress: Progress) -> Result<PathBuf> {
    let dir = dirs.app.join("app");
    let end = ["-setup.exe", ".AppImage", ".deb"].into_iter().find(|e| f.path.ends_with(e)).context("Unbekanntes Paket")?;
    let to = dir.join(format!("Psychose-Updater-{}{end}", f.sha256.get(..16).context("Ungültige Prüfsumme")?));
    if check(&to, f) {
        return Ok(to);
    }
    fs::create_dir_all(&dir)?;
    // Pakete früherer Versionen werden nicht mehr gebraucht
    for old in fs::read_dir(&dir)?.flatten().filter(|e| e.file_name().to_string_lossy().starts_with("Psychose-Updater-")) {
        let _ = fs::remove_file(old.path());
    }
    let tmp = dir.join(format!("Psychose-Updater-{}.tmp", random_hex(4)?));
    let load = || -> Result<()> {
        let (mut r, mut w) = (std::io::Read::take(http::open(&address(from, f))?, f.size + 1), fs::File::create(&tmp)?);
        let (mut buf, mut done) = (vec![0; 1 << 18], 0u64);
        loop {
            let n = std::io::Read::read(&mut r, &mut buf)?;
            if n == 0 {
                break;
            }
            w.write_all(&buf[..n])?;
            done += n as u64;
            progress(Step { text: "Lade neue Version der App".into(), done: done >> 20, total: f.size >> 20, bytes: done });
        }
        w.sync_all()?;
        if !check(&tmp, f) {
            bail!("Die neue Version der App kam beschädigt an");
        }
        Ok(())
    };
    let res = load();
    if res.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    res?;
    fs::rename(&tmp, &to)?;
    Ok(to)
}

pub fn check(p: &Path, f: &AppFile) -> bool {
    p.is_file() && digest_file("sha256", p).is_ok_and(|h| h == f.sha256)
}

/// Tauscht das laufende AppImage aus. Das alte läuft bis zum Beenden weiter.
pub fn replace(new: &Path, target: &Path) -> Result<()> {
    let tmp = target.with_extension("neu");
    let run = || -> Result<()> {
        fs::copy(new, &tmp)?;
        #[cfg(unix)]
        fs::set_permissions(&tmp, std::os::unix::fs::PermissionsExt::from_mode(0o755))?;
        fs::rename(&tmp, target)?;
        Ok(())
    };
    run().inspect_err(|_| {
        let _ = fs::remove_file(&tmp);
    }).with_context(|| format!("{} ersetzen", target.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versionen_und_namen() {
        assert!(newer("0.10.0", "0.9.9") && !newer("0.1.0", "0.1.0") && !newer("0.1", "0.0.1") && !newer("x", "0.0.1"));
        assert_eq!(package("Psychose Updater_0.2.0_x64-setup.exe"), Some(("windows", "0.2.0")));
        assert_eq!(package("Psychose.Updater_0.2.0_amd64.AppImage"), Some(("linux", "0.2.0")));
        assert_eq!(package("Psychose Updater_0.2.0_amd64.deb"), None);
        assert_eq!(package("andere-setup.exe"), None);
    }
}
