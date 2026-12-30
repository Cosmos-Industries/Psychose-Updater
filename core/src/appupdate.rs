//! Neue Versionen der App selbst. Sie liegen neben dem Pack und sind mit demselben Admin-Schlüssel unterschrieben.
use crate::{http, launchers::Dirs, location::Location, sign, step::{Progress, Step}, util::*};
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, io::Write, path::{Path, PathBuf}};

pub const INDEX: &str = "app.json";
const MAX: u64 = 400 << 20;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AppRelease {
    pub format: u32,
    /// Version der App. Der Name des Feldes unterscheidet die Datei von `latest.json`.
    pub app: String,
    pub time: u64,
    /// "windows" und "linux"
    pub files: BTreeMap<String, AppFile>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AppFile {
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
    let to = dir.join(f.path.rsplit('/').next().unwrap_or_default());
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
        let (mut r, mut w) = (std::io::Read::take(http::open(&from.url(&f.path))?, f.size + 1), fs::File::create(&tmp)?);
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
