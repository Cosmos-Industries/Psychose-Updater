//! Passt die installierte Version zum Minecraft-Server? Der Server meldet beim Aktualisieren, was bei ihm läuft.
//! Es bleibt beim Hinweis, das Spiel startet immer. Ohne Meldung gilt die neueste veröffentlichte Version.
use crate::{http, link, location::Location, pack::{Latest, Release, Side}, update::State, util::write_atomic};
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::{collections::{BTreeMap, BTreeSet}, fs, path::Path};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Running {
    pub version: String,
    pub sequence: u64,
    pub mods: BTreeMap<String, Shared>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shared {
    pub version: String,
    pub hash: String,
}

/// So groß darf die Meldung sein
pub const MAX: u64 = 256 << 10;

/// Version, die zum Mitspielen passt
#[derive(Clone, Debug)]
pub struct Want {
    pub run: Running,
    /// vom Server selbst gemeldet, sonst nur die neueste veröffentlichte Version
    pub reported: bool,
}

/// Der eigene Server (`psychose serve`): Speicherort des Packs oder die Adresse für Fehlerberichte.
pub fn base(from: &Location, reports: &str) -> Option<String> {
    match from {
        _ if !reports.is_empty() => Some(reports.trim_end_matches('/').into()),
        Location::Web { base, .. } => Some(base.clone()),
        Location::Github { .. } | Location::Releases { .. } => None,
    }
}

const MOD: &[u8] = include_bytes!("../assets/psychose-server.jar");
pub const MOD_FILE: &str = "mods/psychose-server.jar";

/// Richtet den Briefkasten ein: eine kleine Mod, die auf dem Minecraft-Port Berichte annimmt und die Version nennt.
pub fn mailbox(dir: &Path, keys: &[String], run: &Running) -> Result<()> {
    let own = dir.join("psychose-server");
    write_atomic(&own.join("server.json"), &serde_json::to_vec(run)?)?;
    write_atomic(&own.join("schluessel.txt"), keys.join("\n").as_bytes())?;
    if fs::read(dir.join(MOD_FILE)).ok().as_deref() != Some(MOD) {
        write_atomic(&dir.join(MOD_FILE), MOD)?;
    }
    Ok(())
}

/// Der Minecraft-Server meldet seine Version.
pub fn announce(base: &str, token: &str, run: &Running) -> Result<()> {
    let (code, body) = http::send(http::Method::Put, &format!("{base}/server"), &[("authorization", &format!("Bearer {token}"))], &serde_json::to_vec(run)?)?;
    if code != 201 {
        bail!("{base} antwortet mit Fehler {code}: {}", http::short(&body));
    }
    Ok(())
}

fn running(base: &str) -> Result<Running> {
    serde_json::from_slice(&http::get(&format!("{base}/server"), MAX)?).context("Antwort des Servers")
}

/// `None` heißt: nicht feststellbar, zum Beispiel offline.
pub fn want(from: &Location, reports: &str, game: &str, have: u64, latest: Option<&Latest>, cache: &Path) -> Option<Want> {
    if let Some(run) = base(from, reports).and_then(|b| running(&b).ok()) {
        return Some(Want { run, reported: true });
    }
    if let Some(run) = Some(game).filter(|g| !g.is_empty()).and_then(|g| serde_json::from_slice(&link::version(g).ok()?).ok()) {
        return Some(Want { run, reported: true });
    }
    let l = latest?;
    // GitHub liefert manchmal einige Minuten lang einen alten Stand, deshalb zählt hier nur ein neuerer
    let mods = if l.sequence > have { shared(&from.release(l, cache).ok()?) } else { BTreeMap::new() };
    Some(Want { run: Running { version: l.version.clone(), sequence: l.sequence, mods }, reported: false })
}

/// Hinweis für den Spieler. Er sperrt nichts: Einzelspieler geht immer, und reine Client- oder Server-Mods zählen nicht.
pub fn mismatch(have: &State, want: &Want) -> Option<String> {
    let (a, b) = (&have.shared, &want.run.mods);
    if have.sequence == want.run.sequence || !want.reported && have.sequence > want.run.sequence {
        return None;
    }
    let mut diff = Vec::new();
    for name in a.keys().chain(b.keys()).collect::<BTreeSet<_>>() {
        match (a.get(name), b.get(name)) {
            (Some(x), Some(y)) if x.hash != y.hash => diff.push(format!("{name} (du {}, Server {})", x.version, y.version)),
            (Some(_), None) => diff.push(format!("{name} (fehlt auf dem Server)")),
            (None, Some(_)) => diff.push(format!("{name} (fehlt bei dir)")),
            _ => {}
        }
    }
    let list = match diff.len() {
        0 => return None,
        n @ 4.. => format!("{} und {} weitere", diff[..3].join(", "), n - 3),
        _ => diff.join(", "),
    };
    let help = if have.sequence < want.run.sequence { "Mit dem Update passt es wieder." } else { "Der Server braucht noch das Update." };
    Some(format!("Deine Version {} passt nicht zum Server (Version {}): {list}. Einzelspieler geht, auf den Server kommst du so vielleicht nicht. {help}", have.version, want.run.version))
}

/// Mods, die Client und Server gemeinsam brauchen. Optionale zählen nicht, die darf jeder weglassen.
pub fn shared(r: &Release) -> BTreeMap<String, Shared> {
    let mods = r.items.iter().filter(|i| i.side == Side::Both).filter_map(|i| i.managed.as_ref().map(|m| (i, m))).filter(|(_, m)| !m.option.as_ref().is_some_and(|o| o.optional));
    mods.map(|(i, m)| {
        let version = r.meta.mods.iter().find(|x| x.name == m.name).map(|x| x.version.clone()).unwrap_or_default();
        (m.name.clone(), Shared { version, hash: i.hash.to_ascii_lowercase() })
    }).collect()
}
