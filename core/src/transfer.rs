//! Umzug in einen anderen Launcher. Es wird nur kopiert, die alte Instanz bleibt unverändert liegen.
use crate::{setup::HELPER_FILE, step::Step, step::Progress, update::{Updater, mod_ids}, util::*};
use anyhow::{Context, Result, bail};
use std::{collections::BTreeSet, fs, path::Path};

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct What {
    pub worlds: bool,
    /// Tasten, Grafik, Serverliste, geänderte Configs, Ressourcenpakete und Shader
    pub settings: bool,
    pub mods: bool,
    pub screenshots: bool,
}

#[derive(Debug, Default)]
pub struct Moved {
    pub copied: usize,
    /// gab es im Ziel schon und wurde nicht überschrieben
    pub skipped: Vec<String>,
}

const MAPS: [&str; 5] = ["journeymap", "xaero", "XaeroWaypoints", "XaeroWorldMap", "schematics"];
const OPTIONS: [&str; 4] = ["options.txt", "optionsof.txt", "optionsshaders.txt", "servers.dat"];

fn files(root: &Path, rel: &str, out: &mut Vec<String>) -> Result<()> {
    let Ok(m) = root.join(rel).symlink_metadata() else { return Ok(()) };
    if m.is_file() {
        out.push(rel.into());
    } else if m.is_dir() {
        for e in fs::read_dir(root.join(rel))? {
            files(root, &format!("{rel}/{}", e?.file_name().to_str().context("Dateiname ist kein gültiger Text")?), out)?;
        }
    }
    Ok(())
}

/// Kopiert und vergleicht danach, erst dann bekommt die Datei ihren Namen.
fn copy(from: &Path, to: &Path) -> Result<()> {
    let dir = to.parent().context("Pfad ohne Ordner")?;
    fs::create_dir_all(dir)?;
    let tmp = dir.join(format!(".psychose-{}.tmp", random_hex(6)?));
    let res = (|| {
        fs::copy(from, &tmp)?;
        if digest_file("sha256", from)? != digest_file("sha256", &tmp)? {
            bail!("Kopie ist beschädigt");
        }
        fs::rename(&tmp, to)?;
        Ok(())
    })();
    if res.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    res.with_context(|| format!("{} kopieren", from.display()))
}

pub fn transfer(from: &Updater, to: &Updater, what: What, progress: Progress) -> Result<Moved> {
    if from.dir.canonicalize()? == to.dir.canonicalize()? {
        bail!("Alter und neuer Ordner sind gleich");
    }
    let (_a, _b) = (from.lock()?, to.lock()?);
    let state = from.state()?.unwrap_or_default();
    let mut m = Moved::default();

    if what.worlds {
        for e in fs::read_dir(from.dir.join("saves")).into_iter().flatten() {
            let e = e?;
            let name = e.file_name().to_str().context("Name der Welt ist kein gültiger Text")?.to_string();
            let target = to.dir.join("saves").join(&name);
            if !e.file_type()?.is_dir() {
                continue;
            }
            if target.exists() {
                m.skipped.push(format!("Welt {name}"));
                continue;
            }
            let mut list = Vec::new();
            files(&from.dir, &format!("saves/{name}"), &mut list)?;
            // Erst vollständig daneben aufbauen, damit nie eine halbe Welt auftaucht
            let tmp = to.dir.join(".psychose").join(format!("welt-{}", random_hex(4)?));
            let res = list.iter().filter(|f| !f.ends_with("/session.lock")).enumerate().try_for_each(|(n, f)| {
                progress(Step::of(format!("Kopiere Welt {name}"), n as u64 + 1, list.len() as u64));
                copy(&from.dir.join(f), &tmp.join(&f[7 + name.len()..]))
            });
            let res = res.and_then(|()| {
                fs::create_dir_all(&tmp)?;
                fs::create_dir_all(to.dir.join("saves"))?;
                Ok(fs::rename(&tmp, &target)?)
            });
            if res.is_err() && tmp.exists() {
                let _ = fs::remove_dir_all(&tmp);
            }
            res?;
            m.copied += list.len();
        }
    }

    // (Datei, darf Vorhandenes ersetzen)
    let mut list = Vec::new();
    let mut add = |names: &[&str], replace: bool| -> Result<()> {
        for n in names {
            let mut v = Vec::new();
            files(&from.dir, n, &mut v)?;
            list.extend(v.into_iter().map(|f| (f, replace)));
        }
        Ok(())
    };
    if what.worlds {
        add(&MAPS, false)?;
    }
    if what.settings {
        add(&OPTIONS, true)?;
        add(&["config"], true)?;
        add(&["resourcepacks", "shaderpacks"], false)?;
    }
    if what.screenshots {
        add(&["screenshots"], false)?;
    }
    if what.mods {
        let ids = |d: &Path| -> BTreeSet<String> { fs::read_dir(d.join("mods")).into_iter().flatten().flatten().flat_map(|e| mod_ids(&e.path())).collect() };
        let there = ids(&to.dir);
        for e in fs::read_dir(from.dir.join("mods")).into_iter().flatten() {
            let e = e?;
            let path = format!("mods/{}", e.file_name().to_str().context("Dateiname ist kein gültiger Text")?);
            if !e.file_type()?.is_file() || state.files.contains_key(&path) || path == HELPER_FILE {
                continue;
            }
            if mod_ids(&e.path()).iter().any(|i| there.contains(i)) {
                m.skipped.push(path);
            } else {
                list.push((path, false));
            }
        }
    }
    let total = list.len() as u64;
    for (n, (f, replace)) in list.into_iter().enumerate() {
        let (a, b) = (from.dir.join(&f), to.dir.join(&f));
        // Unveränderte Pack-Dateien bringt der Updater selbst mit
        if let Some(t) = state.files.get(&f)
            && digest_file(&t.format, &a)? == t.hash
        {
            continue;
        }
        if b.is_file() && digest_file("sha256", &a)? == digest_file("sha256", &b)? {
            continue;
        }
        if b.exists() {
            if !replace {
                m.skipped.push(f);
                continue;
            }
            to.set_aside(&f)?;
        }
        progress(Step::of(format!("Übernehme {f}"), n as u64 + 1, total));
        copy(&a, &b)?;
        m.copied += 1;
    }
    progress(Step::new("Umzug fertig"));
    Ok(m)
}
