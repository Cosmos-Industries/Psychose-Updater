//! Verlauf: hält fest, was der Updater wann in welchem Launcher geändert hat.
use crate::{launchers::Dirs, update::Report};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::{fs, io::Write, path::PathBuf, time::{SystemTime, UNIX_EPOCH}};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    /// Sekunden seit 1970
    pub time: u64,
    /// Name des Launchers, leer bei allgemeinen Einträgen
    pub launcher: String,
    pub title: String,
    pub lines: Vec<String>,
    pub error: bool,
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn file(dirs: &Dirs) -> PathBuf {
    dirs.app.join("verlauf.jsonl")
}

pub fn add(dirs: &Dirs, launcher: &str, title: impl Into<String>, lines: Vec<String>, error: bool) -> Result<()> {
    let p = file(dirs);
    fs::create_dir_all(&dirs.app)?;
    if fs::metadata(&p).is_ok_and(|m| m.len() > 1 << 20) {
        fs::rename(&p, p.with_extension("alt.jsonl"))?;
    }
    let e = Entry { time: now(), launcher: launcher.into(), title: title.into(), lines, error };
    // eine Zeile je Eintrag, in einem Schreibvorgang: Launcher und App schreiben manchmal gleichzeitig
    let line = serde_json::to_string(&e)? + "\n";
    fs::OpenOptions::new().create(true).append(true).open(p)?.write_all(line.as_bytes())?;
    Ok(())
}

/// Neueste Einträge zuerst
pub fn read(dirs: &Dirs, max: usize) -> Vec<Entry> {
    let p = file(dirs);
    let mut all = Vec::new();
    for f in [p.with_extension("alt.jsonl"), p] {
        let t = fs::read(f).unwrap_or_default();
        all.extend(String::from_utf8_lossy(&t).lines().filter_map(|l| serde_json::from_str::<Entry>(l).ok()));
    }
    all.into_iter().rev().take(max).collect()
}

/// Alle Änderungen eines Updates als lesbare Zeilen
pub fn lines(r: &Report) -> Vec<String> {
    let list = [
        ("Neu", &r.added),
        ("Ersetzt", &r.replaced),
        ("Entfernt", &r.removed),
        ("Deine Änderung bleibt", &r.kept),
        ("Gesichert in .psychose/konflikte", &r.conflicts),
        ("Achtung, doppelte Mod", &r.duplicates),
    ];
    list.into_iter().flat_map(|(t, l)| l.iter().map(move |x| format!("{t}: {x}"))).collect()
}

pub fn add_report(dirs: &Dirs, launcher: &str, r: &Report) -> Result<()> {
    if r.current || r.skipped {
        return Ok(());
    }
    add(dirs, launcher, format!("Version {} installiert", r.version), lines(r), false)
}
