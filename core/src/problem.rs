//! Findet heraus, warum etwas nicht geklappt hat: beim Updater selbst und bei abgestürztem Minecraft.
use crate::{history::now, launchers::{Dirs, Install}, update::{Updater, game_running, mod_ids, read_json}, util::*};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, io::{Read, Seek, SeekFrom}, path::{Path, PathBuf}, time::UNIX_EPOCH};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    #[default]
    Update,
    Minecraft,
    /// Absturz des Updaters
    App,
}

/// Was die Oberfläche als Knopf anbietet
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase", tag = "do")]
pub enum Fix {
    Repair,
    Rollback,
    /// eigene Mod ausschalten
    Disable { path: String },
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Problem {
    pub id: String,
    pub time: u64,
    pub source: Source,
    pub launcher: String,
    pub dir: PathBuf,
    pub title: String,
    /// Ursache in einfachen Worten
    pub cause: String,
    /// was jetzt hilft
    pub help: String,
    pub fix: Option<Fix>,
    /// ursprüngliche Meldung
    pub detail: String,
    pub log: Option<PathBuf>,
    /// löst sich von selbst oder durch den Spieler, ein Bericht hilft niemandem
    pub harmless: bool,
    pub sent: bool,
}

struct Found {
    cause: String,
    help: String,
    fix: Option<Fix>,
    harmless: bool,
}

fn found(cause: impl Into<String>, help: impl Into<String>) -> Found {
    Found { cause: cause.into(), help: help.into(), fix: None, harmless: false }
}

/// Hält ein anderes Programm die Datei offen? Unter Linux stört das nie.
pub fn in_use(e: &anyhow::Error) -> bool {
    cfg!(windows) && e.chain().filter_map(|c| c.downcast_ref::<std::io::Error>()).any(|i| matches!(i.raw_os_error(), Some(32 | 33)))
}

/// Fehler des Updaters. `online` prüft, ob das Internet überhaupt geht.
pub fn explain(e: &anyhow::Error, online: impl Fn() -> bool) -> Problem {
    let text = format!("{e:#}");
    let io = e.chain().filter_map(|c| c.downcast_ref::<std::io::Error>()).next();
    let has = |w: &str| text.contains(w);
    let own = |f: Found| Found { harmless: true, ..f };
    let f = if io.is_some_and(|i| i.kind() == std::io::ErrorKind::StorageFull) {
        own(found("Auf der Festplatte ist kein Platz mehr.", "Mach etwas Platz frei, danach geht es von selbst weiter."))
    } else if has("Minecraft läuft noch") && !has("ersetzen") {
        own(found("Minecraft läuft gerade.", "Das Update kommt, sobald du das Spiel schließt."))
    } else if in_use(e) || io.is_some_and(|i| i.kind() == std::io::ErrorKind::PermissionDenied) {
        own(found("Eine Datei ist gerade gesperrt oder darf nicht geändert werden.", "Schließe Minecraft und den Launcher. Wenn es bleibt, blockiert vielleicht der Virenscanner den Ordner."))
    } else if has("ist nicht erreichbar") {
        if online() {
            found("Das Internet geht, aber der Speicherort des Modpacks antwortet nicht.", "Der Updater versucht es weiter. Bleibt es so, muss der Admin nachsehen.")
        } else {
            own(found("Du hast gerade keine Internetverbindung.", "Du kannst mit der installierten Version spielen. Der Updater versucht es von selbst weiter."))
        }
    } else if has("Prüfsumme") {
        found("Eine geladene Datei kam verändert oder unvollständig an.", "Sie wurde nicht installiert. Der Updater lädt sie gleich noch einmal.")
    } else if has("Unterschrift") || has("unterschrieben") {
        found("Diese Version ist nicht vom Admin unterschrieben.", "Sie wurde nicht installiert, deine Version bleibt. Sag dem Admin Bescheid.")
    } else if has("(404)") {
        found("Eine Datei fehlt am Speicherort des Modpacks.", "Das kann nur der Admin beheben. Deine Version bleibt spielbar.")
    } else if has("antwortet mit Fehler") {
        found("Der Server mit dem Modpack hat eine Störung.", "Der Updater versucht es weiter. Deine Version bleibt spielbar.")
    } else if has("Java fehlt") || has("schließe den") {
        own(found(text.clone(), "Danach geht es von selbst weiter."))
    } else {
        found("Unerwarteter Fehler, die Ursache ließ sich nicht automatisch bestimmen.", "Mit einem Fehlerbericht kann der Admin nachsehen.")
    };
    Problem { title: "Update hat nicht geklappt".into(), cause: f.cause, help: f.help, fix: f.fix, harmless: f.harmless, detail: text, time: now(), ..Default::default() }
}

fn mtime(p: &Path) -> u64 {
    fs::metadata(p).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as u64)
}

/// Anfang und Ende einer Datei, Logs können sehr groß sein
pub(crate) fn excerpt(p: &Path, max: u64) -> String {
    let read = || -> Result<Vec<u8>> {
        let mut f = fs::File::open(p)?;
        let len = f.metadata()?.len();
        let mut b = Vec::new();
        if len <= max {
            f.read_to_end(&mut b)?;
            return Ok(b);
        }
        (&mut f).take(max / 4).read_to_end(&mut b)?;
        b.extend_from_slice("\n[… gekürzt …]\n".as_bytes());
        f.seek(SeekFrom::End(-((max / 4 * 3) as i64)))?;
        f.take(max).read_to_end(&mut b)?;
        Ok(b)
    };
    String::from_utf8_lossy(&read().unwrap_or_default()).into_owned()
}

/// NeoForge meldet Ladefehler nur im Log und in einem Fenster, ohne Absturzbericht
const LOAD_ERROR: [&str; 3] = ["Error during pre-loading phase", "Missing or unsupported mandatory dependencies", "Failed to complete lifecycle event"];

/// Sucht nach einem Absturz seit dem letzten Aufruf.
pub fn crash(dir: &Path) -> Option<(PathBuf, String)> {
    let mark = dir.join(".psychose/abstuerze");
    let since: Option<u64> = fs::read_to_string(&mark).ok().and_then(|t| t.trim().parse().ok());
    let mut files: Vec<PathBuf> = fs::read_dir(dir.join("crash-reports")).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "txt")).collect();
    files.extend(fs::read_dir(dir).into_iter().flatten().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("hs_err_pid")).map(|e| e.path()));
    let log = dir.join("logs/latest.log");
    files.push(log.clone());
    files.sort_by_key(|p| std::cmp::Reverse((mtime(p), *p != log)));
    let newest = files.first().map(|p| mtime(p)).unwrap_or(0);
    let Some(since) = since else {
        // Beim ersten Mal nur merken, alte Abstürze sind kein Thema mehr
        let _ = write_atomic(&mark, newest.to_string().as_bytes());
        return None;
    };
    if newest <= since || game_running(dir) {
        return None;
    }
    let _ = write_atomic(&mark, newest.to_string().as_bytes());
    let new = |p: &&PathBuf| mtime(p) > since;
    files.iter().filter(new).find(|p| **p != log).cloned().map(|p| {
        let t = excerpt(&p, 1 << 20);
        (p, t)
    }).or_else(|| {
        let t = excerpt(&log, 4 << 20);
        LOAD_ERROR.iter().any(|w| t.contains(w)).then_some((log, t))
    })
}

/// Zahlen einer Version vergleichen: 21.1.219 > 21.1.200
fn version(v: &str) -> Vec<u64> {
    v.split(|c: char| !c.is_ascii_digit()).filter_map(|p| p.parse().ok()).collect()
}

/// Mod-ID → (Datei, eigene Mod des Spielers?)
fn jars(u: &Updater) -> BTreeMap<String, (String, bool)> {
    let mut out = BTreeMap::new();
    for e in fs::read_dir(u.dir.join("mods")).into_iter().flatten().flatten() {
        let path = format!("mods/{}", e.file_name().to_string_lossy());
        if path.ends_with(".jar") {
            let own = !u.owns(&path);
            out.extend(mod_ids(&e.path()).into_iter().map(|id| (id, (path.clone(), own))));
        }
    }
    out
}

fn blame(id: &str, mods: &BTreeMap<String, (String, bool)>, why: &str) -> Found {
    match mods.get(id) {
        Some((path, true)) => Found { fix: Some(Fix::Disable { path: path.clone() }), harmless: true, ..found(format!("{why} Es ist eine Mod, die du selbst hinzugefügt hast: {path}."), "Schalte sie aus und starte noch einmal.") },
        _ => found(why, "Die Mod gehört zum Pack. Schick dem Admin einen Bericht."),
    }
}

/// Ursache eines Minecraft-Absturzes aus Bericht oder Log
fn analyse(text: &str, u: &Updater) -> Found {
    let mods = jars(u);
    let mut neo: Option<(String, String)> = None;
    for (n, l) in text.lines().enumerate() {
        // "Mod create requires neoforge 21.1.219 or above"
        let Some((_, rest)) = l.split_once("Mod ").filter(|(_, r)| r.contains(" requires ")) else { continue };
        let Some((id, need)) = rest.split_once(" requires ") else { continue };
        let (what, want) = need.split_once(' ').unwrap_or((need, ""));
        if id.contains(' ') || what.is_empty() {
            continue;
        }
        if mods.get(id).is_some_and(|m| m.1) {
            return blame(id, &mods, &format!("Die Mod {id} braucht {what} {want}."));
        }
        if what != "neoforge" {
            return blame(id, &mods, &format!("Der Mod {id} fehlt etwas: {what} {want}."));
        }
        let v = want.split(' ').next().unwrap_or("").to_string();
        let now = text.lines().nth(n + 1).and_then(|l| l.rsplit_once(" is ")).map_or("", |x| x.1).to_string();
        if neo.as_ref().is_none_or(|o| version(&v) > version(&o.0)) {
            neo = Some((v, now));
        }
    }
    if let Some((want, now)) = neo {
        let pack = u.state().ok().flatten().and_then(|s| s.versions.get("neoforge").cloned()).unwrap_or_default();
        return if !now.is_empty() && now != pack && version(&pack) >= version(&want) {
            Found { harmless: true, ..found(format!("Das Spiel lief mit NeoForge {now}, das Pack braucht {pack}."), format!("Stelle im Launcher für diese Instanz NeoForge {pack} ein.")) }
        } else {
            found(format!("Die Mods im Pack brauchen NeoForge {want} oder neuer, eingestellt ist {now}."), "Das muss der Admin im Pack ändern. Schick ihm einen Bericht.")
        };
    }
    let has = |w: &str| text.contains(w);
    let own = |f: Found| Found { harmless: true, ..f };
    if has("OutOfMemoryError") {
        return own(found("Minecraft hatte zu wenig Arbeitsspeicher.", "Gib der Instanz im Launcher mehr Speicher, 6 bis 8 GB sind für dieses Pack ein guter Wert, und schließe andere Programme."));
    }
    if has("UnsupportedClassVersionError") || has("compiled by a more recent version of the Java Runtime") {
        return own(found("Minecraft wurde mit einer zu alten Java-Version gestartet.", "Stelle im Launcher Java 21 ein oder lass ihn Java selbst auswählen."));
    }
    let driver = ["nvoglv", "atio", "ig9icd", "ig11icd", "igxelp", "ig75icd", "libGLX", "_dri.so", "libgallium", "amdvlk"];
    let frame = text.lines().skip_while(|l| !l.contains("Problematic frame")).nth(1).unwrap_or("");
    if ["GLFW error 65542", "GLFW error 65543", "Pixel format not accelerated", "does not appear to support OpenGL"].iter().any(|w| has(w)) || driver.iter().any(|d| frame.contains(d)) {
        return own(found("Der Grafiktreiber hat Minecraft beendet oder unterstützt es nicht.", "Aktualisiere den Treiber deiner Grafikkarte und starte den Computer neu."));
    }
    if ["ZipException", "zip END header not found", "Invalid or corrupt jarfile"].iter().any(|w| has(w)) {
        return Found { fix: Some(Fix::Repair), ..found("Eine Mod-Datei ist beschädigt.", "Der Updater hat die Dateien des Packs geprüft. Starte noch einmal.") };
    }
    // NeoForge nennt im Bericht die Datei, sonst zählt die erste Mod in der Aufrufliste
    let file = text.lines().find_map(|l| l.trim().strip_prefix("Mod File: ")).and_then(|f| f.trim().rsplit(['/', '\\']).next().map(|f| format!("mods/{f}")));
    let id = file.and_then(|f| mods.iter().find(|m| m.1.0 == f).map(|m| m.0.clone())).or_else(|| {
        text.lines().filter_map(|l| l.trim().strip_prefix("at TRANSFORMER/")?.split(['@', '/']).next()).find(|id| !matches!(*id, "minecraft" | "neoforge")).map(String::from)
    });
    match id {
        Some(id) => blame(&id, &mods, &format!("Der Absturz kommt wahrscheinlich aus der Mod {id}.")),
        None => found("Minecraft ist abgestürzt, die Ursache ließ sich nicht automatisch bestimmen.", "Schick dem Admin einen Bericht, dann kann er nachsehen."),
    }
}

pub fn explain_crash(i: &Install, u: &Updater, log: PathBuf, text: &str) -> Problem {
    let mut f = analyse(text, u);
    let line = |w: &str| text.lines().find(|l| l.contains(w)).map(|l| l.trim().to_string());
    let detail = line("Description:").or_else(|| LOAD_ERROR.iter().find_map(|w| line(w))).unwrap_or_default();
    // Kurz nach einem Update ist die vorherige Version ein guter Ausweg
    let fresh = now().saturating_sub(mtime(&u.own("undo.json")) / 1000) < 2 * 86400;
    if f.fix.is_none() && !f.harmless && fresh && u.previous().is_some() {
        f.help += " Bis dahin kannst du zur vorherigen Version zurück, auf den Server kommst du damit vielleicht nicht.";
        f.fix = Some(Fix::Rollback);
    }
    let title = if text.contains("---- Minecraft Crash Report") || log.extension().is_some_and(|x| x == "log") && !log.ends_with("latest.log") { "Minecraft ist abgestürzt" } else { "Minecraft konnte nicht laden" };
    Problem { source: Source::Minecraft, title: title.into(), cause: f.cause, help: f.help, fix: f.fix, harmless: f.harmless, detail, log: Some(log), launcher: i.launcher.name().into(), dir: i.dir.clone(), time: now(), ..Default::default() }
}

fn file(dirs: &Dirs) -> PathBuf {
    dirs.app.join("probleme.json")
}

pub fn list(dirs: &Dirs) -> Vec<Problem> {
    read_json(&file(dirs)).ok().flatten().unwrap_or_default()
}

fn save(dirs: &Dirs, l: &[Problem]) -> Result<()> {
    write_atomic(&file(dirs), &serde_json::to_vec_pretty(l)?)
}

/// Merkt sich ein Problem. Liefert `false`, wenn genau dieses schon bekannt ist.
pub fn add(dirs: &Dirs, mut p: Problem) -> Result<bool> {
    let mut l = list(dirs);
    if p.source == Source::Update && l.iter().any(|x| x.source == p.source && x.dir == p.dir && x.detail == p.detail) {
        return Ok(false);
    }
    // Je Ordner nur der neueste Stand, ein neuer Absturz ersetzt den alten
    l.retain(|x| x.source != p.source || x.dir != p.dir);
    p.id = random_hex(6)?;
    l.insert(0, p);
    l.truncate(20);
    save(dirs, &l)?;
    Ok(true)
}

/// Update hat wieder geklappt
pub fn solved(dirs: &Dirs, dir: &Path) {
    edit(dirs, |l| l.retain(|p| p.source != Source::Update || p.dir != dir));
}

pub fn edit(dirs: &Dirs, f: impl FnOnce(&mut Vec<Problem>)) {
    let mut l = list(dirs);
    let before = l.clone();
    f(&mut l);
    if l != before {
        let _ = save(dirs, &l);
    }
}

/// Hält Abstürze des Updaters fest. Beim nächsten Start zeigt die App sie an.
pub fn catch_panics(dirs: &Dirs, program: &'static str) {
    let (dirs, before) = (dirs.clone(), std::panic::take_hook());
    std::panic::set_hook(Box::new(move |info| {
        before(info);
        let text = format!("{program} {} auf {}\n{info}\n\n{}", env!("CARGO_PKG_VERSION"), std::env::consts::OS, std::backtrace::Backtrace::force_capture());
        let log = dirs.app.join("abstuerze").join(format!("{}.txt", now()));
        let _ = write_atomic(&log, text.as_bytes());
        let p = Problem {
            source: Source::App,
            title: "Der Updater ist abgestürzt".into(),
            cause: "Das ist ein Fehler im Updater, nicht bei dir.".into(),
            help: "Deine Dateien sind sicher: Ein halbes Update macht er beim nächsten Mal rückgängig. Schick bitte einen Bericht.".into(),
            detail: info.to_string(),
            log: Some(log),
            time: now(),
            ..Default::default()
        };
        let _ = add(&dirs, p);
    }));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{launchers::Kind, pack::Side};
    use anyhow::Context;

    #[test]
    fn updater_fehler() {
        let io = |k: std::io::ErrorKind| Err::<(), _>(std::io::Error::from(k)).context("mods/a.jar ersetzen").unwrap_err();
        let t = |e: anyhow::Error, on: bool| { let p = explain(&e, || on); (p.cause, p.harmless) };
        assert!(t(io(std::io::ErrorKind::StorageFull), true).0.contains("kein Platz"));
        assert!(t(io(std::io::ErrorKind::PermissionDenied), true).0.contains("gesperrt"));
        let net = || anyhow::anyhow!("https://a.de ist nicht erreichbar");
        assert!(t(net(), false).0.contains("keine Internet") && t(net(), false).1);
        assert!(t(net(), true).0.contains("antwortet nicht") && !t(net(), true).1);
        assert!(t(anyhow::anyhow!("x"), true).0.contains("Unerwartet"));
    }

    fn jar(p: &Path, id: &str) {
        let mut z = zip::ZipWriter::new(fs::File::create(p).unwrap());
        z.start_file("META-INF/neoforge.mods.toml", zip::write::SimpleFileOptions::default()).unwrap();
        std::io::Write::write_all(&mut z, format!("[[mods]]\nmodId=\"{id}\"\n").as_bytes()).unwrap();
        z.finish().unwrap();
    }

    #[test]
    fn minecraft_abstuerze() {
        let tmp = tempfile::TempDir::new().unwrap();
        let dir = tmp.path();
        fs::create_dir_all(dir.join("mods")).unwrap();
        jar(&dir.join("mods/meine-1.jar"), "meine");
        jar(&dir.join("mods/create-1.jar"), "create");
        write_atomic(&dir.join(".psychose/state.json"), br#"{"version":"1","sequence":1,"highest":1,"versions":{"neoforge":"21.1.200"},"files":{"mods/create-1.jar":{"format":"sha256","hash":"0","managed":true}},"choices":{}}"#).unwrap();
        let u = Updater { dir: dir.into(), cache: dir.into(), side: Side::Client, keys: vec![] };
        let i = Install { launcher: Kind::Modrinth, dir: dir.into(), data: dir.into() };
        let go = |t: &str| explain_crash(&i, &u, dir.join("logs/latest.log"), t);
        // Wortlaut aus einem echten Lauf mit NeoForge 21.1.200
        let real = "[ne.ne.fm.ModLoader/CORE]: Error during pre-loading phase: Mod create requires neoforge 21.1.219 or above\nCurrently, neoforge is 21.1.200\n\nError during pre-loading phase: Mod sodium requires neoforge 21.1.262 or above\nCurrently, neoforge is 21.1.200\n";
        let p = go(real);
        assert!(p.cause.contains("21.1.262") && p.cause.contains("21.1.200") && !p.harmless, "{p:?}");
        assert!(go(&real.replace("is 21.1.200", "is 21.1.100").replace("21.1.219", "21.1.150").replace("21.1.262", "21.1.150")).harmless);
        assert_eq!(go("phase: Mod meine requires jei 19 or above\n").fix, Some(Fix::Disable { path: "mods/meine-1.jar".into() }));
        assert!(go("java.lang.OutOfMemoryError: Java heap space").cause.contains("Arbeitsspeicher"));
        assert!(go("# Problematic frame:\n# C  [nvoglv64.dll+0x1]").cause.contains("Grafiktreiber"));
        let trace = |m: &str| format!("---- Minecraft Crash Report ----\nDescription: Ticking entity\njava.lang.NullPointerException\n\tat TRANSFORMER/minecraft@1.21.1/net.minecraft.A.b(A.java:1)\n\tat TRANSFORMER/{m}@1/x.Y.z(Y.java:2)\n");
        let p = go(&trace("create"));
        assert!(p.cause.contains("create") && p.fix.is_none() && p.title.contains("abgestürzt") && p.detail.contains("Ticking"), "{p:?}");
        assert!(matches!(go(&trace("meine")).fix, Some(Fix::Disable { .. })));
        assert!(go("nichts").cause.contains("nicht automatisch"));

        // Finden: alte Abstürze zählen nicht, jeder neue nur einmal
        fs::create_dir_all(dir.join("crash-reports")).unwrap();
        fs::write(dir.join("crash-reports/crash-1.txt"), "alt").unwrap();
        assert!(crash(dir).is_none() && crash(dir).is_none());
        std::thread::sleep(std::time::Duration::from_millis(20));
        fs::write(dir.join("crash-reports/crash-2.txt"), trace("create")).unwrap();
        assert!(crash(dir).unwrap().0.ends_with("crash-2.txt") && crash(dir).is_none());
        std::thread::sleep(std::time::Duration::from_millis(20));
        fs::create_dir_all(dir.join("logs")).unwrap();
        fs::write(dir.join("logs/latest.log"), "alles gut").unwrap();
        assert!(crash(dir).is_none());
        std::thread::sleep(std::time::Duration::from_millis(20));
        fs::write(dir.join("logs/latest.log"), real).unwrap();
        assert!(crash(dir).unwrap().0.ends_with("latest.log"));
    }
}
