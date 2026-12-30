//! Richtet Psychose in einem Launcher ein und hält danach NeoForge passend zum Pack.
use crate::{http, launchers::*, location::Location, pack::{Latest, Release, Side}, step::{Progress, Step}, transfer::{Moved, transfer}, update::{Report, Updater, game_running, read_json}, util::*};
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, io::{Cursor, Write}, path::{Path, PathBuf}, process::Command, time::{Duration, Instant}};

pub const NEOFORGE: &str = "https://maven.neoforged.net/releases/net/neoforged/neoforge";
/// Erkennungsdatei in der Import-Datei. Sie enthält nur eine Zufallsnummer, die der Updater selbst vergeben hat.
const MARKER: &str = "psychose-updater.json";

/// Kleine NeoForge-Erweiterung, die den Updater startet, bevor die Mods eingelesen werden (Quelltext in `helfer/`)
const HELPER: &[u8] = include_bytes!("../assets/psychose-start.jar");
pub const HELPER_FILE: &str = "mods/psychose-start.jar";

/// .psychose/quelle.json: woher diese Instanz ihre Updates bekommt
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Quelle {
    pub from: String,
    pub keys: Vec<String>,
    /// „Nicht mehr nutzen“: Instanz bleibt, bekommt aber keine Updates mehr
    #[serde(default)]
    pub paused: bool,
}

impl Quelle {
    pub fn read(dir: &Path) -> Result<Quelle> {
        read_json(&dir.join(".psychose/quelle.json"))?.with_context(|| format!("In {} ist Psychose nicht eingerichtet", dir.display()))
    }
    pub fn write(&self, dir: &Path) -> Result<()> {
        write_atomic(&dir.join(".psychose/quelle.json"), &serde_json::to_vec_pretty(self)?)
    }
}

pub struct Setup<'a> {
    pub dirs: &'a Dirs,
    pub quelle: Quelle,
    pub choices: BTreeMap<String, bool>,
    pub progress: Progress<'a>,
    /// Adresse der NeoForge-Installer
    pub neoforge: &'a str,
    /// Programm, das Prism vor dem Spielstart ausführt
    pub exe: PathBuf,
}

#[allow(clippy::large_enum_variant)] // es gibt immer nur einen Wert davon
pub enum Outcome {
    Done(Install, Report),
    /// Diese Datei muss der Spieler einmal im Launcher importieren
    Import(PathBuf),
}

pub fn updater(dirs: &Dirs, dir: &Path, keys: &[String]) -> Updater {
    Updater { dir: dir.into(), cache: dirs.cache(), side: Side::Client, keys: keys.to_vec() }
}

impl Setup<'_> {
    fn say(&self, t: impl Into<String>) {
        (self.progress)(Step::new(t));
    }

    fn fill(&self, dir: &Path) -> Result<Report> {
        fs::create_dir_all(dir)?;
        let r = updater(self.dirs, dir, &self.quelle.keys).update(&self.quelle.from.parse()?, &self.choices, false, self.progress)?;
        self.quelle.write(dir)?;
        Ok(r)
    }

    fn done(&self, launcher: Kind, dir: PathBuf, data: PathBuf, r: Report) -> Result<Outcome> {
        let i = Install { launcher, dir, data };
        add_helper(&i, &self.exe)?;
        let mut reg = self.dirs.registry()?;
        reg.pending.retain(|p| p.launcher != launcher);
        if !reg.installs.iter().any(|x| x.dir == i.dir) {
            reg.installs.push(i.clone());
        }
        self.dirs.save(&reg)?;
        Ok(Outcome::Done(i, r))
    }

    /// Vorhandenen Spielordner übernehmen. Einstellungen, Tasten, Welten und eigene Mods bleiben.
    pub fn adopt(&self, launcher: Kind, dir: &Path) -> Result<Outcome> {
        if !dir.is_dir() {
            bail!("Den Ordner {} gibt es nicht", dir.display());
        }
        let r = self.fill(dir)?;
        self.done(launcher, dir.canonicalize()?, PathBuf::new(), r)
    }

    /// `wait`: so lange auf den Import warten, falls der Launcher einen braucht
    pub fn run(&self, l: &Launcher, wait: Duration) -> Result<Outcome> {
        if let Some(i) = self.dirs.registry()?.installs.into_iter().find(|i| i.launcher == l.kind && i.data == l.data && i.dir.is_dir()) {
            self.say(format!("{} ist schon eingerichtet", l.kind.name()));
            let r = self.fill(&i.dir)?;
            ensure_loader(&i, &r.versions, self.neoforge, self.dirs, self.progress)?;
            add_helper(&i, &self.exe)?;
            return Ok(Outcome::Done(i, r));
        }
        match l.kind.how() {
            How::Instance => self.instance(l),
            How::Profile => self.profile(l),
            How::Mrpack | How::Zip => self.import(l, wait),
            How::Folder => bail!("Für einen eigenen Ordner bitte --dir angeben"),
        }
    }

    /// Prism und MultiMC: Instanz in einem Zwischenordner fertig bauen, dann erst sichtbar machen.
    fn instance(&self, l: &Launcher) -> Result<Outcome> {
        let root = l.roots.first().context("Ordner der Instanzen ist nicht bekannt")?;
        fs::create_dir_all(root)?;
        let name = (1..).map(|n| if n == 1 { "Psychose".to_string() } else { format!("Psychose {n}") }).find(|n| !root.join(n).exists()).unwrap();
        let tmp = root.join(format!(".psychose-{}", random_hex(4)?));
        let build = || -> Result<Report> {
            self.say(format!("Lege Instanz „{name}“ im {} an", l.kind.name()));
            let r = self.fill(&tmp.join("minecraft"))?;
            let v = |k: &str| r.versions.get(k).cloned().with_context(|| format!("Das Pack nennt keine Version für {k}"));
            let pack = json!({"formatVersion": 1, "components": [
                {"uid": "net.minecraft", "version": v("minecraft")?, "important": true},
                {"uid": "net.neoforged", "version": v("neoforge")?}]});
            write_atomic(&tmp.join("mmc-pack.json"), &serde_json::to_vec_pretty(&pack)?)?;
            let exe = if l.flatpak {
                // Flatpak sieht nur den eigenen Ordner, deshalb liegt das Programm in der Instanz
                let to = tmp.join("psychose");
                fs::copy(&self.exe, &to)?;
                root.join(&name).join("psychose")
            } else {
                self.exe.clone()
            };
            write_atomic(&tmp.join("instance.cfg"), instance_cfg(l.kind, &name, &exe, memory_gb()).as_bytes())?;
            Ok(r)
        };
        let made = build().and_then(|r| {
            fs::rename(&tmp, root.join(&name)).context("Instanz anlegen")?;
            Ok(r)
        });
        if made.is_err() && tmp.exists() {
            let _ = fs::remove_dir_all(&tmp); // eigener Zwischenordner, der Launcher kennt ihn noch nicht
        }
        self.done(l.kind, root.join(&name).join("minecraft"), l.data.clone(), made?)
    }

    fn profile(&self, l: &Launcher) -> Result<Outcome> {
        let dir = l.data.join("psychose");
        let r = self.fill(&dir)?;
        let i = Install { launcher: l.kind, dir: dir.clone(), data: l.data.clone() };
        ensure_loader(&i, &r.versions, self.neoforge, self.dirs, self.progress)?;
        self.done(l.kind, dir, l.data.clone(), r)
    }

    /// Füllt die Instanz, die der Launcher beim Import angelegt hat.
    pub fn complete(&self, l: &Launcher, dir: PathBuf) -> Result<Outcome> {
        self.say(format!("Import in {} gefunden", l.kind.name()));
        let r = self.fill(&dir)?;
        self.done(l.kind, dir, l.data.clone(), r)
    }

    /// Kleine Import-Datei mit Minecraft- und NeoForge-Version. Die Mods lädt danach der Updater.
    fn import(&self, l: &Launcher, wait: Duration) -> Result<Outcome> {
        let mut reg = self.dirs.registry()?;
        let zip = l.kind.how() == How::Zip;
        let file = import_path(self.dirs, l.kind);
        let id = match reg.pending.iter().find(|p| p.launcher == l.kind) {
            Some(p) => p.id.clone(),
            None => {
                let p = Pending { launcher: l.kind, id: random_hex(16)?, then: None };
                reg.pending.push(p.clone());
                self.dirs.save(&reg)?;
                p.id
            }
        };
        let until = Instant::now() + wait;
        let mut told = false;
        loop {
            if let Some(dir) = imported(l, &id) {
                return self.complete(l, dir);
            }
            if !told {
                self.say("Erstelle Import-Datei");
                let from: Location = self.quelle.from.parse()?;
                let latest = from.latest(&self.quelle.keys)?;
                write_atomic(&file, &import_file(zip, &from.release(&latest)?, &latest, &id)?)?;
                self.say(format!("Warte, bis du die Datei in {} importiert hast: {}", l.kind.name(), file.display()));
                told = true;
            }
            if Instant::now() >= until || l.roots.is_empty() {
                return Ok(Outcome::Import(file));
            }
            std::thread::sleep(Duration::from_secs(2));
        }
    }
}

pub fn import_path(dirs: &Dirs, k: Kind) -> PathBuf {
    let id = serde_json::to_value(k).ok().and_then(|v| v.as_str().map(String::from)).unwrap_or_default();
    dirs.app.join("import").join(format!("Psychose-{id}.{}", if k.how() == How::Zip { "zip" } else { "mrpack" }))
}

/// Sucht die Instanz, die aus der Import-Datei mit dieser Nummer entstanden ist.
pub fn imported(l: &Launcher, id: &str) -> Option<PathBuf> {
    l.roots.iter().find_map(|r| find_marker(r, id, if l.kind == Kind::Dawn { 6 } else { 3 }))
}

/// Sorgt dafür, dass der Updater vor dem Spiel läuft, auch wenn der Launcher keinen Startbefehl kennt.
/// Prism und MultiMC haben den Startbefehl, der noch früher läuft.
pub fn add_helper(i: &Install, exe: &Path) -> Result<()> {
    if i.launcher.how() == How::Instance || game_running(&i.dir) {
        return Ok(());
    }
    let own = i.dir.join(".psychose");
    // Flatpak sieht nur den eigenen Ordner, deshalb liegt das Programm dort daneben
    let flatpak = i.dir.components().any(|c| c.as_os_str() == ".var");
    if flatpak {
        replace_exe(exe, &own.join("psychose"))?;
    }
    let start = if flatpak { "psychose" } else { exe.to_str().context("Ordnername ist kein gültiger Text")? };
    write_atomic(&own.join("start"), start.as_bytes())?;
    let jar = i.dir.join(HELPER_FILE);
    if fs::read(&jar).ok().as_deref() != Some(HELPER) {
        write_atomic(&jar, HELPER)?;
    }
    Ok(())
}

/// Der Ordner bleibt, bekommt aber keine Updates mehr.
pub fn rest(dir: &Path, q: Quelle) -> Result<()> {
    Quelle { paused: true, ..q }.write(dir)?;
    match fs::remove_file(dir.join(HELPER_FILE)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e).context("Starthilfe entfernen"),
        _ => Ok(()),
    }
}

/// Zweiter Teil des Umzugs: Daten kopieren, danach die alte Instanz ruhen lassen.
pub fn finish_move(dirs: &Dirs, m: &Move, new: &Install, progress: Progress) -> Result<Moved> {
    let quelle = Quelle::read(&m.from)?;
    let moved = transfer(&updater(dirs, &m.from, &quelle.keys), &updater(dirs, &new.dir, &quelle.keys), m.what, progress)?;
    let mut reg = dirs.registry()?;
    if !m.keep {
        rest(&m.from, quelle)?;
        reg.installs.retain(|i| i.dir != m.from);
    }
    // Wer umzieht, will ab jetzt im neuen Launcher spielen
    if let Some(n) = reg.installs.iter().position(|i| i.dir == new.dir) {
        let i = reg.installs.remove(n);
        reg.installs.insert(0, i);
    }
    dirs.save(&reg)?;
    Ok(moved)
}

fn find_marker(dir: &Path, id: &str, depth: u32) -> Option<PathBuf> {
    if let Ok(Some(v)) = read_json::<Value>(&dir.join(MARKER))
        && v["id"] == id
    {
        return Some(dir.into());
    }
    if depth == 0 {
        return None;
    }
    let subs = fs::read_dir(dir).ok()?.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir()));
    subs.into_iter().find_map(|e| find_marker(&e.path(), id, depth - 1))
}

/// `.mrpack` (Modrinth, NoRisk, Dawn, ATLauncher, GDLauncher) oder CurseForge-Zip
pub fn import_file(curse: bool, r: &Release, l: &Latest, id: &str) -> Result<Vec<u8>> {
    let v = |k: &str| r.versions.get(k).with_context(|| format!("Das Pack nennt keine Version für {k}"));
    let (mc, neo) = (v("minecraft")?, v("neoforge")?);
    let (name, index) = if curse {
        ("manifest.json", json!({"minecraft": {"version": mc, "modLoaders": [{"id": format!("neoforge-{neo}"), "primary": true}]},
            "manifestType": "minecraftModpack", "manifestVersion": 1, "name": "Psychose", "version": l.version, "author": "TGI", "files": [], "overrides": "overrides"}))
    } else {
        ("modrinth.index.json", json!({"formatVersion": 1, "game": "minecraft", "versionId": l.version, "name": "Psychose", "files": [],
            "dependencies": {"minecraft": mc, "neoforge": neo}}))
    };
    let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let o = zip::write::SimpleFileOptions::default();
    z.start_file(name, o)?;
    z.write_all(&serde_json::to_vec_pretty(&index)?)?;
    z.start_file(format!("overrides/{MARKER}"), o)?;
    z.write_all(json!({"id": id}).to_string().as_bytes())?;
    Ok(z.finish()?.into_inner())
}

/// Die Hälfte des Arbeitsspeichers, mindestens 4 und höchstens 8 GB
fn memory_gb() -> u64 {
    let mut s = sysinfo::System::new();
    s.refresh_memory();
    (s.total_memory() >> 31).clamp(4, 8)
}

fn instance_cfg(kind: Kind, name: &str, exe: &Path, gb: u64) -> String {
    // Schrägstriche funktionieren auch auf Windows und müssen nicht maskiert werden
    let exe = if cfg!(windows) { exe.display().to_string().replace('\\', "/") } else { exe.display().to_string() };
    let mem = gb * 1024;
    let rest = format!("InstanceType=OneSix\nname={name}\niconKey=default\nOverrideMemory=true\nMinMemAlloc=1024\nMaxMemAlloc={mem}\nOverrideCommands=true\n");
    if kind == Kind::Multimc {
        return format!("{rest}PreLaunchCommand=\"{exe}\" before-start\n");
    }
    let cmd = format!("\"{exe}\" before-start").replace('\\', "\\\\").replace('"', "\\\"");
    format!("[General]\nConfigVersion=1.2\n{rest}PreLaunchCommand=\"{cmd}\"\n")
}

/// Passt NeoForge an, wenn das Pack eine andere Version braucht. Liefert einen Hinweis, falls der Spieler selbst etwas tun muss.
pub fn ensure_loader(i: &Install, versions: &BTreeMap<String, String>, base: &str, dirs: &Dirs, progress: Progress) -> Result<Option<String>> {
    let (Some(mc), Some(neo)) = (versions.get("minecraft"), versions.get("neoforge")) else { return Ok(None) };
    match i.launcher.how() {
        How::Instance => {
            let file = i.dir.parent().context("Instanz ohne Ordner")?.join("mmc-pack.json");
            let mut v: Value = read_json(&file)?.context("mmc-pack.json fehlt")?;
            let mut changed = false;
            for c in v["components"].as_array_mut().into_iter().flatten() {
                let want = match c["uid"].as_str() {
                    Some("net.minecraft") => mc,
                    Some("net.neoforged") => neo,
                    _ => continue,
                };
                if c["version"] != want.as_str() {
                    c["version"] = want.as_str().into();
                    if let Some(o) = c.as_object_mut() {
                        o.shift_remove("cachedVersion");
                    }
                    changed = true;
                }
            }
            if !changed {
                return Ok(None);
            }
            if launcher_running(i.launcher) {
                return Ok(Some(format!("Das Pack braucht NeoForge {neo}. Schließe den {} kurz, dann stellt der Updater das um.", i.launcher.name())));
            }
            progress(Step::new(format!("Stelle auf NeoForge {neo} um")));
            write_atomic(&file, &serde_json::to_vec_pretty(&v)?)?;
            Ok(None)
        }
        How::Profile => {
            let id = format!("neoforge-{neo}");
            // Der Installer legt die Versionsdatei an, bevor er fertig ist. Deshalb zählt nur unser eigener Vermerk.
            let ok = i.data.join("versions").join(&id).join("psychose-fertig");
            if !ok.is_file() {
                install_neoforge(&i.data, neo, base, dirs, progress)?;
                write_atomic(&ok, b"")?;
            }
            for p in PROFILES.iter().map(|p| i.data.join(p)).filter(|p| p.is_file()) {
                let mut v: Value = read_json(&p)?.context("Profile fehlen")?;
                let old = v["profiles"]["psychose"].clone();
                if old["lastVersionId"] == id.as_str() {
                    continue;
                }
                if launcher_running(i.launcher) {
                    bail!("Bitte schließe den Minecraft Launcher, sonst überschreibt er das neue Profil. Danach noch einmal starten.");
                }
                progress(Step::new("Lege Profil im Minecraft Launcher an"));
                let now = "2026-01-01T00:00:00.000Z";
                let mut n = if old.is_object() { old } else { json!({"name": "Psychose", "type": "custom", "icon": "Crafting_Table", "created": now, "lastUsed": now, "javaArgs": format!("-Xmx{}G", memory_gb())}) };
                n["gameDir"] = i.dir.to_str().context("Ordnername ist kein gültiger Text")?.into();
                n["lastVersionId"] = id.as_str().into();
                if !v["profiles"].is_object() {
                    v["profiles"] = json!({});
                }
                v["profiles"]["psychose"] = n;
                let backup = p.with_extension("json.psychose-sicherung");
                if !backup.exists() {
                    fs::copy(&p, backup)?;
                }
                write_atomic(&p, &serde_json::to_vec_pretty(&v)?)?;
            }
            Ok(None)
        }
        _ => {
            // Diese Launcher verwalten NeoForge selbst
            let file = i.dir.join(".psychose/neoforge");
            let before = fs::read_to_string(&file).unwrap_or_default();
            if before == *neo {
                return Ok(None);
            }
            write_atomic(&file, neo.as_bytes())?;
            Ok((!before.is_empty()).then(|| format!("Das Pack braucht jetzt NeoForge {neo}. Bitte im {} für diese Instanz umstellen.", i.launcher.name())))
        }
    }
}

fn install_neoforge(mc: &Path, version: &str, base: &str, dirs: &Dirs, progress: Progress) -> Result<()> {
    if version.is_empty() || !version.chars().all(|c| c.is_ascii_alphanumeric() || ".-".contains(c)) {
        bail!("Ungültige NeoForge-Version {version:?}");
    }
    let java = find_java(mc).context("Java fehlt noch. Starte im Minecraft Launcher einmal Minecraft 1.21.1, dann wird es mitgeliefert.")?;
    progress(Step::new(format!("Lade NeoForge {version}")));
    let url = format!("{base}/{version}/neoforge-{version}-installer.jar");
    let jar = http::get(&url, 200 << 20)?;
    let want = String::from_utf8(http::get(&format!("{url}.sha256"), 1024)?)?;
    if sha256(&jar) != want.trim().to_lowercase() {
        bail!("Prüfsumme des NeoForge-Installers stimmt nicht");
    }
    let work = dirs.app.join("neoforge");
    let file = work.join("installer.jar");
    write_atomic(&file, &jar)?;
    progress(Step::new(format!("Installiere NeoForge {version}, das dauert einen Moment")));
    let mut cmd = Command::new(java);
    cmd.args(["-jar", "installer.jar", "--installClient"]).arg(mc).current_dir(&work);
    let utf8 = ["LC_ALL", "LC_CTYPE", "LANG"].iter().any(|v| std::env::var(v).is_ok_and(|v| v.to_lowercase().contains("utf")));
    if cfg!(unix) && !utf8 {
        cmd.env("LC_ALL", "C.UTF-8"); // sonst findet Java keine Ordner mit Umlauten
    }
    let out = cmd.output().context("NeoForge-Installer starten")?;
    if !out.status.success() || !mc.join(format!("versions/neoforge-{version}/neoforge-{version}.json")).is_file() {
        let text = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
        let tail: Vec<&str> = text.lines().rev().take(5).collect();
        bail!("NeoForge ließ sich nicht installieren:\n{}", tail.into_iter().rev().collect::<Vec<_>>().join("\n"));
    }
    Ok(())
}

/// Java, das der Minecraft Launcher mitbringt, sonst das vom System
fn find_java(mc: &Path) -> Option<PathBuf> {
    let exe = if cfg!(windows) { "java.exe" } else { "java" };
    fn search(d: &Path, exe: &str, depth: u32) -> Option<PathBuf> {
        let f = d.join("bin").join(exe);
        if f.is_file() {
            return Some(f);
        }
        let mut subs: Vec<PathBuf> = fs::read_dir(d).ok()?.flatten().map(|e| e.path()).filter(|p| depth > 0 && p.is_dir()).collect();
        subs.sort_by_key(|p| !p.ends_with("java-runtime-delta")); // Java 21, passend zu 1.21.1
        subs.iter().find_map(|p| search(p, exe, depth - 1))
    }
    search(&mc.join("runtime"), exe, 4)
        .or_else(|| Some(PathBuf::from(std::env::var_os("JAVA_HOME")?).join("bin").join(exe)).filter(|p| p.is_file()))
        .or_else(|| std::env::split_paths(&std::env::var_os("PATH")?).map(|p| p.join(exe)).find(|p| p.is_file()))
}

fn launcher_running(k: Kind) -> bool {
    let names: &[&str] = match k {
        Kind::Prism => &["prismlauncher"],
        Kind::Multimc => &["multimc"],
        Kind::Minecraft => &["minecraftlauncher", "minecraft-launc", "minecraft.exe"],
        _ => return false,
    };
    let mut s = sysinfo::System::new();
    s.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
    s.processes().values().any(|p| {
        let n = p.name().to_string_lossy().to_lowercase();
        names.iter().any(|x| n.starts_with(x))
    })
}

/// Legt das Programm an einen festen Platz, damit der Startbefehl auch nach dem Aufräumen der Downloads funktioniert.
pub fn install_self(dirs: &Dirs) -> Result<PathBuf> {
    install_exe(dirs, &std::env::current_exe()?)
}

/// Wie `install_self` für das Befehlszeilenprogramm, das neben der App liegt. Erneuert auch die Kopien in Flatpak-Instanzen.
pub fn install_exe(dirs: &Dirs, me: &Path) -> Result<PathBuf> {
    let to = dirs.app.join("bin").join(if cfg!(windows) { "psychose.exe" } else { "psychose" });
    replace_exe(me, &to)?;
    for i in dirs.registry()?.installs.into_iter().filter(|i| i.dir.is_dir()) {
        add_helper(&i, &to)?;
        if let Some(copy) = i.dir.parent().map(|p| p.join("psychose")).filter(|p| i.launcher.how() == How::Instance && p.is_file()) {
            replace_exe(me, &copy)?;
        }
    }
    Ok(to)
}

fn replace_exe(me: &Path, to: &Path) -> Result<()> {
    if to.is_file() && (me == to || digest_file("sha256", to)? == digest_file("sha256", me)?) {
        return Ok(());
    }
    fs::create_dir_all(to.parent().unwrap())?;
    let tmp = to.with_extension("neu");
    fs::copy(me, &tmp)?; // übernimmt auf Linux das Ausführrecht
    if to.exists() {
        // Ein laufendes Programm lässt sich auf Windows umbenennen, aber nicht überschreiben
        let _ = fs::remove_file(to.with_extension("alt"));
        fs::rename(to, to.with_extension("alt"))?;
    }
    fs::rename(&tmp, to)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startbefehl() {
        let c = instance_cfg(Kind::Prism, "Psychose", Path::new("/home/a b/psychose"), 4);
        assert!(c.contains("PreLaunchCommand=\"\\\"/home/a b/psychose\\\" before-start\"\n") && c.starts_with("[General]\nConfigVersion"), "{c}");
        assert!(instance_cfg(Kind::Multimc, "P", Path::new("/x"), 4).contains("PreLaunchCommand=\"/x\" before-start\n"));
    }
}
