//! Ganzer Ablauf vom Veröffentlichen bis zum Zurückrollen, für jeden Speicherort gleich.
use base64::{Engine, prelude::BASE64_STANDARD as B64};
use ed25519_dalek::SigningKey;
use psychose::{engine::{Engine as App, Event}, launchers::{Dirs, Install, Kind, Launcher}, location::Location, pack::*, setup::*, step::Step, transfer::{What, transfer}, publish::*, serve::Host, sign, update::*, util::*};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::{Path, PathBuf}, sync::{Arc, Mutex}, time::Duration};
use tempfile::TempDir;
use tiny_http::{Method, Response, Server};

const TOKEN: &str = "test-token-mit-mehr-als-24-zeichen";

fn http(f: impl Fn(&Method, &str, &str, Vec<u8>) -> (u16, Vec<u8>) + Send + 'static) -> String {
    let s = Server::http("127.0.0.1:0").unwrap();
    let base = format!("http://{}", s.server_addr().to_ip().unwrap());
    std::thread::spawn(move || {
        while let Ok(mut rq) = s.recv() {
            let mut b = Vec::new();
            rq.as_reader().read_to_end(&mut b).unwrap();
            let auth = rq.headers().iter().find(|h| h.field.equiv("Authorization")).map(|h| h.value.to_string()).unwrap_or_default();
            let (code, body) = f(&rq.method().clone(), rq.url(), &auth, b);
            let _ = rq.respond(Response::from_data(body).with_status_code(code));
        }
    });
    base
}

type Jars = Arc<Mutex<BTreeMap<String, (String, Vec<u8>)>>>; // Prüfsumme → (Projekt, Inhalt)

/// Modrinth-Nachbau: kennt alle Mods aus `jars`
fn modrinth(jars: Jars) -> String {
    let own = Arc::new(Mutex::new(String::new()));
    let o = own.clone();
    let base = http(move |_, url, _, body| {
        let jars = jars.lock().unwrap();
        if url == "/v2/version_files" {
            let rq: Value = serde_json::from_slice(&body).unwrap();
            let mut out = json!({});
            for h in rq["hashes"].as_array().unwrap() {
                let h = h.as_str().unwrap();
                if let Some((p, data)) = jars.get(h) {
                    out[h] = json!({"id": &h[..8], "project_id": p, "version_number": String::from_utf8_lossy(data).rsplit(' ').next(),
                        "files": [{"hashes": {"sha512": h}, "url": format!("{}/cdn/{h}", o.lock().unwrap())}]});
                }
            }
            return (200, out.to_string().into_bytes());
        }
        if url.starts_with("/v2/projects") {
            let mut ps: Vec<&String> = jars.values().map(|j| &j.0).collect();
            ps.dedup();
            let list: Vec<Value> = ps.iter().map(|p| json!({"id": p, "slug": p.to_lowercase(), "title": p, "categories": ["optimization"],
                "client_side": "required", "server_side": if **p == "Sodium" { "unsupported" } else { "required" }})).collect();
            return (200, json!(list).to_string().into_bytes());
        }
        match jars.get(url.trim_start_matches("/cdn/")) {
            Some((_, d)) => (200, d.clone()),
            None => (404, vec![]),
        }
    });
    *own.lock().unwrap() = base.clone();
    base
}

#[derive(Default)]
struct Git {
    objects: BTreeMap<String, Value>, // Baum: Pfad → base64, Commit: {tree, parent}
    head: Option<String>,
    public: bool,
}

/// GitHub-Nachbau mit Blobs, Bäumen und Commits. Ein leeres Repo verhält sich wie bei GitHub.
fn github(git: Arc<Mutex<Git>>) -> String {
    http(move |m, url, auth, body| {
        let mut g = git.lock().unwrap();
        let j = |v: Value| (200, v.to_string().into_bytes());
        let files = |g: &Git, commit: &str| g.objects.get(commit).map(|c| g.objects[c["tree"].as_str().unwrap()].clone());
        let dec = |p: &str| psychose::location::decode(p).unwrap();
        if let Some(p) = url.strip_prefix("/raw/o/pack/main/") {
            let f = g.head.clone().and_then(|h| files(&g, &h)).and_then(|f| f[dec(p)].as_str().map(|s| B64.decode(s).unwrap()));
            return f.map_or((404, vec![]), |b| (200, b));
        }
        if auth != format!("Bearer {TOKEN}") {
            return (401, vec![]);
        }
        let Some(p) = url.strip_prefix("/api/repos/o/pack") else { return (404, vec![]) };
        let put = |g: &mut Git, v: Value| {
            let id = random_hex(20).unwrap();
            g.objects.insert(id.clone(), v);
            id
        };
        let rq: Value = serde_json::from_slice(&body).unwrap_or_default();
        match (m, p) {
            (Method::Get, "") => j(json!({"private": !g.public})),
            (Method::Get, "/git/ref/heads/main") => match &g.head {
                Some(h) => j(json!({"object": {"sha": h}})),
                None => (409, b"Git Repository is empty.".to_vec()),
            },
            (Method::Put, "/contents/README.md") => {
                let t = put(&mut g, json!({"README.md": rq["content"]}));
                let c = put(&mut g, json!({"tree": t}));
                g.head = Some(c.clone());
                j(json!({"commit": {"sha": c}}))
            }
            (Method::Get, p) if p.starts_with("/contents/") => {
                let (path, r) = p[10..].split_once("?ref=").unwrap();
                match files(&g, r).unwrap()[dec(path)].as_str() {
                    Some(s) => (200, B64.decode(s).unwrap()),
                    None => (404, vec![]),
                }
            }
            (Method::Get, p) if p.starts_with("/git/commits/") => j(json!({"tree": {"sha": g.objects[&p[13..]]["tree"]}})),
            (Method::Post, "/git/blobs") => {
                let id = put(&mut g, rq["content"].clone());
                j(json!({"sha": id}))
            }
            (Method::Post, "/git/trees") => {
                let mut t = g.objects[rq["base_tree"].as_str().unwrap()].clone();
                for e in rq["tree"].as_array().unwrap() {
                    let c = e["content"].as_str().map(|c| json!(B64.encode(c))).unwrap_or_else(|| g.objects[e["sha"].as_str().unwrap()].clone());
                    t[e["path"].as_str().unwrap()] = c;
                }
                let id = put(&mut g, t);
                j(json!({"sha": id}))
            }
            (Method::Post, "/git/commits") => {
                let id = put(&mut g, json!({"tree": rq["tree"], "parent": rq["parents"][0]}));
                j(json!({"sha": id}))
            }
            (Method::Patch, "/git/refs/heads/main") => {
                let c = rq["sha"].as_str().unwrap().to_string();
                if g.objects[&c]["parent"].as_str() != g.head.as_deref() {
                    return (422, b"Update is not a fast forward".to_vec());
                }
                g.head = Some(c);
                j(json!({}))
            }
            _ => (404, vec![]),
        }
    })
}

struct World {
    game: psychose::status::GameServer,
    tmp: TempDir,
    jars: Jars,
    modrinth: String,
    at: Location,
    folder: Option<PathBuf>,
    key: SigningKey,
    git: Arc<Mutex<Git>>,
}

fn put(p: &Path, s: &str) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, s).unwrap();
}

fn text(p: &Path) -> String {
    fs::read_to_string(p).unwrap_or_else(|_| "fehlt".into())
}

impl World {
    fn new(kind: &str) -> World {
        let tmp = TempDir::new().unwrap();
        let key = SigningKey::from_bytes(&[7; 32]);
        let git = Arc::new(Mutex::new(Git { public: true, ..Default::default() }));
        let (mut folder, dir) = (None, tmp.path().join("server ü"));
        let jars = Jars::default();
        let fake = modrinth(jars.clone());
        let at = if kind == "github" {
            let b = github(git.clone());
            Location::Github { owner: "o".into(), repo: "pack".into(), branch: "main".into(), raw: format!("{b}/raw"), api: format!("{b}/api") }
        } else {
            let h = Host::bind("127.0.0.1:0", dir.clone(), TOKEN.into(), vec![sign::public(&key)]).unwrap();
            let base = format!("http://{}", h.addr().unwrap());
            std::thread::spawn(move || h.run());
            folder = (kind == "ordner").then_some(dir);
            Location::Web { base, modrinth: fake.clone() }
        };
        let w = World { modrinth: fake, tmp, jars, at, folder, key, git, game: Default::default() };
        for (f, p, c) in [("sodium-1.jar", "Sodium", "sodium 1"), ("create-1.jar", "Create", "create 1"), ("map-1.jar", "Map", "map 1")] {
            w.jar(f, p, c);
        }
        put(&w.src("mods/eigene.jar"), "nur beim admin");
        fs::write(w.src("mods/social-credit-2.jar"), w.mod_jar("", "", "socialcredit", "selbst gehostet")).unwrap();
        put(&w.src("config/a b/größe.toml"), "x = 1");
        put(&w.src("config/pflicht.toml"), "p = 1");
        put(&w.src("config/geheim.toml"), "botToken = \"abcdefgh12345\"");
        put(&w.src("config/alt.bak"), "weg");
        fs::create_dir_all(w.dir("")).unwrap();
        w
    }
    fn src(&self, p: &str) -> PathBuf {
        self.tmp.path().join("quelle").join(p)
    }
    fn dir(&self, p: &str) -> PathBuf {
        self.tmp.path().join("spieler").join(p)
    }
    fn jar(&self, file: &str, project: &str, content: &str) {
        put(&self.src(&format!("mods/{file}")), content);
        self.jars.lock().unwrap().insert(digest("sha512", content.as_bytes()).unwrap(), (project.into(), content.into()));
    }
    /// Echte Mod-Datei mit Mod-ID
    fn mod_jar(&self, file: &str, project: &str, id: &str, extra: &str) -> Vec<u8> {
        use std::io::Write;
        let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        z.start_file("META-INF/neoforge.mods.toml", zip::write::SimpleFileOptions::default()).unwrap();
        write!(z, "[[mods]]\nmodId = \"{id}\"\n# {extra}").unwrap();
        let b = z.finish().unwrap().into_inner();
        if !project.is_empty() {
            fs::write(self.src(&format!("mods/{file}")), &b).unwrap();
            self.jars.lock().unwrap().insert(digest("sha512", &b[..]).unwrap(), (project.into(), b.clone()));
        }
        b
    }
    fn dirs(&self) -> Dirs {
        let h = self.tmp.path().join("heim");
        Dirs { data: h.join("daten"), app: h.join("app"), documents: h.join("Documents"), home: h }
    }
    fn quelle(&self) -> Quelle {
        let Location::Web { base, .. } = &self.at else { panic!() };
        Quelle { from: base.clone(), keys: vec![sign::public(&self.key)], paused: false }
    }
    fn setup<'a>(&self, dirs: &'a Dirs, progress: &'a (dyn Fn(Step) + Sync), neoforge: &'a str) -> Setup<'a> {
        let exe = self.tmp.path().join("psychose exe");
        fs::write(&exe, "programm").unwrap();
        Setup { dirs, quelle: self.quelle(), choices: BTreeMap::new(), progress, neoforge, exe }
    }
    fn root(&self) -> PathBuf {
        self.tmp.path().join("server ü")
    }
    fn rules(&self) -> Rules {
        let r: Rules = toml::from_str(
            r#"
            name = "Psychose"
            minecraft = "1.21.1"
            neoforge = "21.1.200"
            include = ["config"]
            exclude = ["*.bak"]
            force = ["config/pflicht*"]
            [[mod]]
            match = "eigene*.jar"
            ignore = true
            [[mod]]
            match = "social-credit-*.jar"
            name = "Social Credit"
            category = "Eigene"
            host = true
            [[mod]]
            match = "map-*.jar"
            optional = true
        "#,
        )
        .unwrap();
        Rules { server: self.game.clone(), ..r }
    }
    fn target(&self) -> Target {
        let mut t = Target::new(&self.at, self.folder.clone(), Some(TOKEN.into())).unwrap();
        t.connect().unwrap();
        t
    }
    fn plan(&self, t: &Target, version: &str) -> anyhow::Result<Plan> {
        let d = Draft { source: &self.src(""), rules: &self.rules(), public: &self.at, version, notes: "Hallo", modrinth: &self.modrinth, time: 1, progress: &|_| {} };
        plan(&d, t, &self.key)
    }
    fn publish(&self, version: &str) -> Plan {
        let t = self.target();
        let p = self.plan(&t, version).unwrap();
        t.upload(&p.files, ("latest.json", &sign::seal(&p.latest, &self.key).unwrap()), version, &|_| {}).unwrap();
        p
    }
    fn updater(&self) -> Updater {
        Updater { dir: self.dir(""), cache: self.tmp.path().join("cache"), side: Side::Client, keys: vec![sign::public(&self.key)] }
    }
    fn update(&self) -> anyhow::Result<Report> {
        self.updater().update(&self.at, &BTreeMap::new(), false, &|_| {})
    }
}

fn ablauf(kind: &str) {
    let w = World::new(kind);
    let p = w.publish("1.0");
    assert_eq!(p.changes.len(), 5, "{:?}", p.changes);
    assert_eq!(p.warnings.len(), 2, "{:?}", p.warnings);
    assert!(w.plan(&w.target(), "1.1").err().unwrap().to_string().contains("nichts geändert"));
    assert!(w.plan(&w.target(), "1.0").err().unwrap().to_string().contains("gibt es schon"));

    // Erste Installation, eigene Dateien des Spielers bleiben
    put(&w.dir("mods/meine.jar"), "meins");
    put(&w.dir("options.txt"), "fov:90");
    let r = w.update().unwrap();
    assert_eq!((r.added.len(), r.version.as_str()), (6, "1.0"), "{r:?}");
    assert_eq!(r.versions["neoforge"], "21.1.200");
    assert_eq!(text(&w.dir("mods/create-1.jar")), "create 1");
    assert_eq!(fs::read(w.dir("mods/social-credit-2.jar")).unwrap(), fs::read(w.src("mods/social-credit-2.jar")).unwrap());
    assert_eq!(text(&w.dir("config/a b/größe.toml")), "x = 1");
    for f in ["mods/map-1.jar", "mods/eigene.jar", "config/alt.bak"] {
        assert!(!w.dir(f).exists(), "{f}");
    }
    assert!(w.update().unwrap().current);
    assert!(w.updater().rollback(&|_| {}).is_err(), "nach der ersten Installation gibt es kein Zurück");

    // Server bekommt keine Client-Mods
    let srv = w.tmp.path().join("mcserver");
    fs::create_dir(&srv).unwrap();
    Updater { dir: srv.clone(), side: Side::Server, ..w.updater() }.update(&w.at, &BTreeMap::new(), false, &|_| {}).unwrap();
    assert!(srv.join("mods/create-1.jar").exists() && !srv.join("mods/sodium-1.jar").exists());

    // Optionale Mod einschalten, Auswahl bleibt gemerkt
    let on = BTreeMap::from([("map".to_string(), true)]);
    assert_eq!(w.updater().update(&w.at, &on, false, &|_| {}).unwrap().added, ["mods/map-1.jar"]);

    // Zweite Version: aktualisiert, entfernt, neu, Configs
    fs::remove_file(w.src("mods/create-1.jar")).unwrap();
    fs::remove_file(w.src("mods/sodium-1.jar")).unwrap();
    w.jar("create-2.jar", "Create", "create 2");
    w.jar("neu-1.jar", "Neu", "neu 1");
    put(&w.src("config/a b/größe.toml"), "x = 2");
    put(&w.src("config/pflicht.toml"), "p = 2");
    put(&w.dir("config/a b/größe.toml"), "x = 99");
    put(&w.dir("config/pflicht.toml"), "p = 99");
    let p = w.publish("1.1");
    let c: Vec<String> = p.changes.iter().map(|c| c.to_string()).collect();
    assert_eq!(c, ["Neu          Neu 1", "Aktualisiert Create 1 auf 2", "Aktualisiert Einstellungen: 2 Dateien", "Entfernt     Sodium"]);
    let r = w.update().unwrap();
    assert_eq!(r.kept, ["config/a b/größe.toml", "config/pflicht.toml"]);
    assert!(r.conflicts.is_empty());
    assert_eq!(text(&w.dir("config/a b/größe.toml")), "x = 99");
    assert_eq!(text(&w.dir("config/pflicht.toml")), "p = 99");
    assert!(!w.dir("mods/create-1.jar").exists() && !w.dir("mods/sodium-1.jar").exists() && w.dir("mods/map-1.jar").exists());
    let log = w.at.release(&w.at.latest(&w.updater().keys).unwrap(), &w.dir("cache")).unwrap().meta.changelog;
    assert_eq!(log.iter().map(|e| e.version.as_str()).collect::<Vec<_>>(), ["1.1", "1.0"]);

    // Zurückrollen, danach nicht sofort wieder aktualisieren
    assert_eq!(w.updater().rollback(&|_| {}).unwrap(), "1.0");
    assert_eq!(text(&w.dir("mods/create-1.jar")), "create 1");
    assert_eq!(text(&w.dir("config/pflicht.toml")), "p = 99");
    assert!(!w.dir("mods/create-2.jar").exists() && !w.dir("mods/neu-1.jar").exists());
    assert!(w.update().unwrap().skipped);
    put(&w.src("config/pflicht.toml"), "p = 3");
    w.publish("1.2");
    assert_eq!(w.update().unwrap().version, "1.2");

    // Reparieren ersetzt beschädigte Mods
    fs::remove_file(w.dir("mods/create-2.jar")).unwrap();
    put(&w.dir("mods/create-2.jar"), "kaputt");
    assert!(w.update().unwrap().current);
    let r = w.updater().update(&w.at, &BTreeMap::new(), true, &|_| {}).unwrap();
    assert_eq!(r.replaced, ["mods/create-2.jar"]);
    assert_eq!(text(&w.dir("mods/create-2.jar")), "create 2");
    assert_eq!((text(&w.dir("mods/meine.jar")), text(&w.dir("options.txt"))), ("meins".into(), "fov:90".into()));

    // Fremder Schlüssel wird abgelehnt
    let fremd = Updater { keys: vec![sign::public(&SigningKey::from_bytes(&[8; 32]))], ..w.updater() };
    assert!(format!("{:#}", fremd.update(&w.at, &BTreeMap::new(), true, &|_| {}).unwrap_err()).contains("unterschrieben"));
}

#[test]
fn ablauf_github() {
    ablauf("github");
}

#[test]
fn ablauf_eigener_server() {
    ablauf("server");
}

#[test]
fn ablauf_ordner() {
    ablauf("ordner");
}

/// Zwei Admins veröffentlichen gleichzeitig: der zweite wird abgewiesen, nichts geht verloren.
fn gleichzeitig(kind: &str) {
    let w = World::new(kind);
    let (a, b) = (w.target(), w.target());
    let (pa, pb) = (w.plan(&a, "1").unwrap(), w.plan(&b, "2").unwrap());
    a.upload(&pa.files, ("latest.json", &sign::seal(&pa.latest, &w.key).unwrap()), "1", &|_| {}).unwrap();
    let e = b.upload(&pb.files, ("latest.json", &sign::seal(&pb.latest, &w.key).unwrap()), "2", &|_| {}).unwrap_err();
    assert!(e.to_string().contains("jemand anderes"), "{e:#}");
    assert_eq!(w.update().unwrap().version, "1");
}

#[test]
fn gleichzeitig_github() {
    gleichzeitig("github");
}

#[test]
fn gleichzeitig_server() {
    gleichzeitig("server");
}

#[test]
fn privates_repo_und_falscher_token() {
    let w = World::new("github");
    w.git.lock().unwrap().public = false;
    let connect = |t: &str| format!("{:#}", Target::new(&w.at, None, Some(t.into())).unwrap().connect().unwrap_err());
    assert!(connect(TOKEN).contains("privat"));
    assert!(connect("falsch").contains("lehnt den Token ab"));

    let w = World::new("server");
    let t = Target::new(&w.at, None, Some("falsch".into())).unwrap();
    let p = w.plan(&t, "1").unwrap();
    assert!(t.upload(&p.files, ("latest.json", b"{}"), "1", &|_| {}).unwrap_err().to_string().contains("Zugang"));
    assert!(!w.tmp.path().join("server ü/versions").exists());
    // Pfade außerhalb und fremde Bereiche
    let base = w.at.url("");
    let auth = format!("Bearer {TOKEN}");
    for bad in ["..%2f..%2fx", "versions/..%2f..%2fx", "etc/passwd", "versions/%2e%2e/x"] {
        let (code, _) = psychose::http::send(psychose::http::Method::Put, &format!("{base}{bad}"), &[("authorization", &auth)], b"x").unwrap();
        assert_eq!(code, 404, "{bad}");
    }
}

#[test]
fn unbekannte_mod_stoppt_veroeffentlichen() {
    let w = World::new("ordner");
    put(&w.src("mods/fremd.jar"), "unbekannt");
    assert!(w.plan(&w.target(), "1").err().unwrap().to_string().contains("fremd.jar"));
}

/// Kaputter Download oder manipulierte Datei: die alte Version bleibt vollständig.
#[test]
fn fehler_lassen_alles_wie_es_war() {
    let w = World::new("ordner");
    w.publish("1");
    w.update().unwrap();
    let vorher = fs::read(w.dir(".psychose/state.json")).unwrap();
    fs::remove_file(w.src("mods/create-1.jar")).unwrap();
    w.jar("create-2.jar", "Create", "create 2");
    let p = w.publish("2");
    let hash = digest("sha512", &b"create 2"[..]).unwrap();
    w.jars.lock().unwrap().get_mut(&hash).unwrap().1 = b"boese".to_vec();
    assert!(format!("{:#}", w.update().unwrap_err()).contains("Prüfsumme"));
    assert_eq!(fs::read(w.dir(".psychose/state.json")).unwrap(), vorher);
    assert!(w.dir("mods/create-1.jar").exists() && !w.dir("mods/create-2.jar").exists());

    // Datei am Speicherort verändert
    w.jars.lock().unwrap().get_mut(&hash).unwrap().1 = b"create 2".to_vec();
    let pack = w.folder.as_ref().unwrap().join(&p.latest.path).join("pack.toml");
    let gut = fs::read(&pack).unwrap();
    fs::write(&pack, "name = \"x\"").unwrap();
    assert!(format!("{:#}", w.update().unwrap_err()).contains("Prüfsumme"));
    fs::write(&pack, gut).unwrap();

    // Ein Ordner blockiert die letzte Datei: vorherige Änderungen werden zurückgenommen
    fs::create_dir_all(w.dir(".psychose/staging")).unwrap();
    fs::remove_dir(w.dir(".psychose/staging")).unwrap();
    fs::create_dir_all(w.dir("mods/create-2.jar/x")).unwrap();
    assert!(w.update().is_err());
    assert!(w.dir("mods/create-1.jar").exists());
    fs::remove_dir_all(w.dir("mods/create-2.jar")).unwrap();
    assert_eq!(w.update().unwrap().version, "2");

    // Alte, echte Unterschrift untergeschoben
    let alt = Latest { sequence: 1, version: "1".into(), ..p.latest };
    fs::write(w.folder.as_ref().unwrap().join("latest.json"), sign::seal(&alt, &w.key).unwrap()).unwrap();
    assert!(w.update().unwrap_err().to_string().contains("ältere Version"));
}

/// Absturz an jeder möglichen Stelle: der nächste Start stellt den alten Stand her und aktualisiert dann.
#[test]
fn absturz_wird_aufgeraeumt() {
    for schritt in 0..=4 {
        let w = World::new("ordner");
        w.publish("1");
        w.update().unwrap();
        let old: Value = serde_json::from_slice(&fs::read(w.dir(".psychose/state.json")).unwrap()).unwrap();
        fs::remove_file(w.src("mods/create-1.jar")).unwrap();
        w.jar("create-2.jar", "Create", "create 2");
        put(&w.src("config/pflicht.toml"), "p = 2");
        w.publish("2");
        let (c2, p2) = (digest("sha512", &b"create 2"[..]).unwrap(), sha256(b"p = 2"));
        let ops = json!([{"path": "mods/create-1.jar", "had_old": true, "new": null},
            {"path": "config/pflicht.toml", "had_old": true, "new": ["sha256", p2]},
            {"path": "mods/create-2.jar", "had_old": false, "new": ["sha512", c2]}]);
        fs::write(w.dir(".psychose/journal.json"), json!({"ops": ops, "old": old}).to_string()).unwrap();
        let backup = |p: &str| {
            let to = w.dir(".psychose/backup").join(p);
            fs::create_dir_all(to.parent().unwrap()).unwrap();
            fs::rename(w.dir(p), to).unwrap();
        };
        if schritt > 0 { backup("mods/create-1.jar") }
        if schritt > 1 { backup("config/pflicht.toml") }
        if schritt > 2 { put(&w.dir("config/pflicht.toml"), "p = 2") }
        if schritt > 3 { put(&w.dir("mods/create-2.jar"), "create 2") }
        // Speicherort weg: es wird nur aufgeräumt
        let weg = Location::Web { base: w.at.url("versions/fehlt"), modrinth: w.modrinth.clone() };
        assert!(w.updater().update(&weg, &BTreeMap::new(), false, &|_| {}).is_err());
        assert_eq!(text(&w.dir("mods/create-1.jar")), "create 1", "Schritt {schritt}");
        assert_eq!(text(&w.dir("config/pflicht.toml")), "p = 1", "Schritt {schritt}");
        assert!(!w.dir("mods/create-2.jar").exists(), "Schritt {schritt}");
        assert!(w.update().unwrap().conflicts.is_empty());
        assert_eq!(text(&w.dir("mods/create-2.jar")), "create 2");
    }
}

#[test]
fn schluessel_und_code() {
    let t = TempDir::new().unwrap();
    let f = t.path().join("k.json");
    assert!(sign::generate(&f, "kurz").is_err());
    let p = sign::generate(&f, "langer code").unwrap();
    assert!(sign::generate(&f, "langer code").is_err(), "nie überschreiben");
    assert_eq!(sign::public(&sign::unlock(&f, "langer code").unwrap()), p);
    assert!(sign::unlock(&f, "falscher code").unwrap_err().to_string().contains("Code"));
}

#[test]
fn boese_packs() {
    let hash = "a".repeat(64);
    for (path, ok) in [("config/a.toml", true), ("../a", false), ("saves/w/level.dat", false), ("Options.txt", false), (".psychose/state.json", false), ("C:/x", false)] {
        let (index, ih) = to_toml(&Index { hash_format: "sha256".into(), files: vec![IndexFile { file: path.into(), hash: hash.clone(), hash_format: None, metafile: false, preserve: false }] }).unwrap();
        let (pack, ph) = to_toml(&Pack { name: "x".into(), author: "".into(), version: "1".into(), pack_format: DEFAULT_FORMAT.into(), index: IndexRef { file: "index.toml".into(), hash_format: "sha256".into(), hash: ih }, versions: BTreeMap::new() }).unwrap();
        let meta = serde_json::to_vec(&Meta::default()).unwrap();
        let l = Latest { format: 1, sequence: 1, previous: None, version: "1".into(), path: "versions/1".into(), pack_sha256: ph, meta_sha256: sha256(&meta), changelog: vec![] };
        let r = Release::load(&l, |p, _| Ok(match p.rsplit('/').next().unwrap() { "index.toml" => index.clone(), "pack.toml" => pack.clone(), _ => meta.clone() }));
        assert_eq!(r.is_ok(), ok, "{path}");
    }
}

fn done(o: Outcome) -> (Install, Report) {
    match o {
        Outcome::Done(i, r) => (i, r),
        Outcome::Import(f) => panic!("Import erwartet: {f:?}"),
    }
}

fn prism(d: &Dirs) -> Launcher {
    put(&d.data.join("PrismLauncher/prismlauncher.cfg"), "[General]\nInstanceDir=instances\n");
    d.detect().into_iter().find(|l| l.kind == Kind::Prism).unwrap()
}

#[test]
fn launcher_werden_erkannt() {
    let w = World::new("ordner");
    let d = w.dirs();
    assert!(d.detect().is_empty());
    let mc = if cfg!(windows) { d.data.join(".minecraft") } else { d.home.join(".minecraft") };
    put(&mc.join("launcher_profiles.json"), "{}");
    put(&d.data.join("ModrinthApp/app.db"), "");
    put(&d.data.join("PrismLauncher/leer.txt"), "deinstalliert");
    fs::create_dir_all(d.home.join("curseforge/minecraft/Instances")).unwrap();
    put(&d.data.join("multimc/multimc.cfg"), &format!("InstanceDir={}\n", d.home.join("mm").display().to_string().replace('\\', "/")));
    let f = d.detect();
    assert_eq!(f.iter().map(|l| l.kind).collect::<Vec<_>>(), [Kind::Modrinth, Kind::Curseforge, Kind::Minecraft, Kind::Multimc]);
    assert_eq!(f[3].roots, [d.home.join("mm")]);
}

#[test]
fn prism_einrichten_und_einstellungen_behalten() {
    let w = World::new("ordner");
    w.publish("1");
    let d = w.dirs();
    let l = prism(&d);
    let steps = Mutex::new(Vec::new());
    let say = |s: Step| steps.lock().unwrap().push(s.to_string());
    let s = w.setup(&d, &say, "");
    let (i, _) = done(s.run(&l, Duration::ZERO).unwrap());
    let inst = d.data.join("PrismLauncher/instances/Psychose");
    assert_eq!(i.dir, inst.join("minecraft"));
    let cfg = text(&inst.join("instance.cfg"));
    assert!(cfg.starts_with("[General]\nConfigVersion") && !cfg.contains("PreLaunchCommand"), "{cfg}");
    assert!(text(&inst.join("mmc-pack.json")).contains("21.1.200"));
    let texte = steps.lock().unwrap().join("\n");
    for t in ["Suche nach Updates", "Lese Modliste von Version 1", "Lade Create, ", "Create ist geladen und geprüft", " von 6", "Installiere Sodium", "Fertig"] {
        assert!(texte.contains(t), "{t} fehlt in\n{texte}");
    }

    // Tasten, Grafik und Configs überleben Update und Zurückrollen
    put(&i.dir.join("options.txt"), "key_key.jump:key.keyboard.j");
    put(&i.dir.join("config/a b/größe.toml"), "x = 7");
    put(&i.dir.join("config/pflicht.toml"), "p = 7");
    put(&i.dir.join("config/eigene-mod.toml"), "e = 7");
    for (p, c) in [("a b/größe.toml", "x = 2"), ("pflicht.toml", "p = 2"), ("geheim.toml", "g = 2")] {
        put(&w.src("config").join(p), c);
    }
    w.publish("2");
    let u = updater(&d, &i.dir, &w.quelle().keys);
    u.update(&w.at, &BTreeMap::new(), false, &|_| {}).unwrap();
    assert_eq!(text(&i.dir.join("config/geheim.toml")), "g = 2");
    put(&i.dir.join("config/geheim.toml"), "g = 7 nach dem Update geändert");
    let pruefe = || {
        for (p, c) in [("options.txt", "key_key.jump:key.keyboard.j"), ("config/a b/größe.toml", "x = 7"), ("config/pflicht.toml", "p = 7"), ("config/eigene-mod.toml", "e = 7"), ("config/geheim.toml", "g = 7 nach dem Update geändert")] {
            assert_eq!(text(&i.dir.join(p)), c, "{p}");
        }
    };
    pruefe();
    u.rollback(&|_| {}).unwrap();
    pruefe();
    put(&w.src("config/geheim.toml"), "g = 3");
    w.publish("3");
    u.update(&w.at, &BTreeMap::new(), false, &|_| {}).unwrap();
    pruefe();

    // Zweites Einrichten nutzt dieselbe Instanz, neue NeoForge-Version wird eingetragen
    done(s.run(&l, Duration::ZERO).unwrap());
    assert_eq!(fs::read_dir(d.data.join("PrismLauncher/instances")).unwrap().count(), 1);
    let v = BTreeMap::from([("minecraft".into(), "1.21.1".into()), ("neoforge".into(), "21.1.999".into())]);
    assert!(ensure_loader(&i, &v, "", &d, &|_| {}).unwrap().is_none());
    assert!(text(&inst.join("mmc-pack.json")).contains("21.1.999"));
}

/// Klappt das Laden nicht, bleibt im Launcher keine halbe Instanz zurück.
#[test]
fn fehlgeschlagene_einrichtung_hinterlaesst_nichts() {
    let w = World::new("ordner");
    w.publish("1");
    w.jars.lock().unwrap().clear();
    let d = w.dirs();
    let l = prism(&d);
    assert!(w.setup(&d, &|_| {}, "").run(&l, Duration::ZERO).is_err());
    assert_eq!(fs::read_dir(d.data.join("PrismLauncher/instances")).unwrap().count(), 0);
    assert!(d.registry().unwrap().installs.is_empty());
}

#[test]
fn import_in_modrinth_und_curseforge() {
    let w = World::new("ordner");
    w.publish("1");
    let d = w.dirs();
    put(&d.data.join("ModrinthApp/app.db"), "");
    fs::create_dir_all(d.home.join("curseforge/minecraft/Instances")).unwrap();
    let s = w.setup(&d, &|_| {}, "");
    for (l, index, needle) in d.detect().iter().zip([("modrinth.index.json", "\"neoforge\": \"21.1.200\""), ("manifest.json", "neoforge-21.1.200")]).map(|(l, (a, b))| (l, a, b)) {
        let Outcome::Import(f) = s.run(l, Duration::ZERO).unwrap() else { panic!() };
        // der Launcher entpackt die Datei in ein neues Profil
        let mut z = zip::ZipArchive::new(fs::File::open(&f).unwrap()).unwrap();
        assert!(std::io::read_to_string(z.by_name(index).unwrap()).unwrap().contains(needle));
        let marker = std::io::read_to_string(z.by_name("overrides/psychose-updater.json").unwrap()).unwrap();
        put(&l.roots[0].join("Fremd/psychose-updater.json"), "{\"id\": \"andere\"}");
        put(&l.roots[0].join("Psychose (1)/psychose-updater.json"), &marker);
        let (i, _) = done(s.run(l, Duration::ZERO).unwrap());
        assert_eq!(i.dir, l.roots[0].join("Psychose (1)"));
        assert!(i.dir.join("mods/create-1.jar").exists() && !l.roots[0].join("Fremd/mods").exists());
    }
    let r = d.registry().unwrap();
    assert_eq!((r.installs.len(), r.pending.len()), (2, 0));
}

#[cfg(unix)]
#[test]
fn minecraft_launcher_mit_neoforge() {
    use std::os::unix::fs::PermissionsExt;
    let w = World::new("ordner");
    w.publish("1");
    let d = w.dirs();
    let mc = d.home.join(".minecraft");
    put(&mc.join("launcher_profiles.json"), r#"{"profiles":{"alt":{"name":"Meins"}},"settings":{"x":1},"version":3}"#);
    let jar = b"installer".to_vec();
    let ok = Arc::new(Mutex::new(false));
    let o = ok.clone();
    let maven = http(move |_, url, _, _| match url {
        "/21.1.200/neoforge-21.1.200-installer.jar" => (200, jar.clone()),
        "/21.1.200/neoforge-21.1.200-installer.jar.sha256" => (200, if *o.lock().unwrap() { sha256(&jar) } else { "0".repeat(64) }.into_bytes()),
        _ => (404, vec![]),
    });
    let java = mc.join("runtime/java-runtime-delta/linux/java-runtime-delta/bin/java");
    // bricht beim ersten Mal ab, nachdem die Versionsdatei schon da ist
    let weiter = w.tmp.path().join("weiter");
    put(&java, &"#!/bin/sh\n[ \"$1 $3\" = \"-jar --installClient\" ] || exit 1\nmkdir -p \"$4/versions/neoforge-21.1.200\"\necho {} > \"$4/versions/neoforge-21.1.200/neoforge-21.1.200.json\"\n[ -e WEITER ]\n".replace("WEITER", weiter.to_str().unwrap()));
    fs::set_permissions(&java, fs::Permissions::from_mode(0o755)).unwrap();
    let l = d.detect().remove(0);
    let s = w.setup(&d, &|_| {}, &maven);
    assert!(s.run(&l, Duration::ZERO).err().unwrap().to_string().contains("Prüfsumme"));
    *ok.lock().unwrap() = true;
    assert!(s.run(&l, Duration::ZERO).err().unwrap().to_string().contains("nicht installieren"));
    assert!(!text(&mc.join("launcher_profiles.json")).contains("psychose"));
    fs::write(&weiter, "").unwrap();
    let (i, _) = done(s.run(&l, Duration::ZERO).unwrap());
    let v: Value = serde_json::from_str(&text(&mc.join("launcher_profiles.json"))).unwrap();
    assert_eq!(v["profiles"]["psychose"]["lastVersionId"], "neoforge-21.1.200");
    assert_eq!(v["profiles"]["psychose"]["gameDir"], i.dir.to_str().unwrap());
    assert_eq!((&v["profiles"]["alt"]["name"], &v["settings"]["x"], &v["version"]), (&json!("Meins"), &json!(1), &json!(3)));
}

/// Vorhandene Instanz mit altem Pack übernehmen: alte Pack-Mods weichen, alles Eigene bleibt.
#[test]
fn alte_instanz_uebernehmen() {
    let w = World::new("ordner");
    w.mod_jar("jei-2.jar", "Jei", "jei", "2");
    w.publish("1");
    let d = w.dirs();
    let dir = w.tmp.path().join("alt");
    put(&dir.join("options.txt"), "tasten");
    put(&dir.join("config/pflicht.toml"), "p = meins");
    fs::create_dir_all(dir.join("mods")).unwrap();
    fs::write(dir.join("mods/jei-1.jar"), w.mod_jar("", "", "jei", "1")).unwrap();
    fs::write(dir.join("mods/meine.jar"), w.mod_jar("", "", "meine", "1")).unwrap();
    let (i, r) = done(w.setup(&d, &|_| {}, "").adopt(Kind::Andere, &dir).unwrap());
    assert_eq!(r.removed, ["mods/jei-1.jar"]);
    assert!(!i.dir.join("mods/jei-1.jar").exists() && i.dir.join("mods/jei-2.jar").exists() && i.dir.join("mods/meine.jar").exists());
    assert_eq!(fs::read_dir(i.dir.join(".psychose/konflikte/mods")).unwrap().count(), 1);
    assert_eq!((text(&i.dir.join("options.txt")), text(&i.dir.join("config/pflicht.toml"))), ("tasten".into(), "p = meins".into()));
    // Später selbst hinzugefügt: nur Hinweis
    fs::write(i.dir.join("mods/jei-9.jar"), w.mod_jar("", "", "jei", "9")).unwrap();
    let r = updater(&d, &i.dir, &w.quelle().keys).update(&w.at, &BTreeMap::new(), true, &|_| {}).unwrap();
    assert_eq!(r.duplicates.len(), 1);
    assert!(i.dir.join("mods/jei-9.jar").exists());
}

#[test]
fn umzug() {
    let w = World::new("ordner");
    w.publish("1");
    let d = w.dirs();
    let (i, _) = done(w.setup(&d, &|_| {}, "").run(&prism(&d), Duration::ZERO).unwrap());
    let (alt, neu) = (i.dir, w.tmp.path().join("neu"));
    fs::create_dir(&neu).unwrap();
    let keys = w.quelle().keys;
    let (a, b) = (updater(&d, &alt, &keys), updater(&d, &neu, &keys));
    b.update(&w.at, &BTreeMap::new(), false, &|_| {}).unwrap();
    for (p, c) in [("options.txt", "tasten"), ("servers.dat", "liste"), ("config/a b/größe.toml", "x = 7"), ("config/jei/mein.ini", "j"), ("saves/Welt ä/level.dat", "welt"), ("saves/Welt ä/session.lock", ""), ("saves/Doppelt/level.dat", "alt"), ("mods/meine.jar", "m"), ("screenshots/1.png", "bild"), ("xaero/karte", "k"), ("logs/latest.log", "log")] {
        put(&alt.join(p), c);
    }
    put(&neu.join("saves/Doppelt/level.dat"), "neu");
    put(&neu.join("options.txt"), "standard");
    let m = transfer(&a, &b, What { worlds: true, settings: true, mods: true, screenshots: true }, &|_| {}).unwrap();
    assert_eq!(m.skipped, ["Welt Doppelt"]);
    for (p, c) in [("options.txt", "tasten"), ("servers.dat", "liste"), ("config/a b/größe.toml", "x = 7"), ("config/jei/mein.ini", "j"), ("saves/Welt ä/level.dat", "welt"), ("saves/Doppelt/level.dat", "neu"), ("mods/meine.jar", "m"), ("screenshots/1.png", "bild"), ("xaero/karte", "k"), ("logs/latest.log", "fehlt"), ("config/pflicht.toml", "p = 1")] {
        assert_eq!(text(&neu.join(p)), c, "{p}");
    }
    assert_eq!(text(&alt.join("saves/Welt ä/level.dat")), "welt");
    assert_eq!(fs::read_dir(neu.join(".psychose/konflikte")).unwrap().count(), 2); // options.txt und config
    // Übernommene Einstellungen überstehen auch das nächste Update
    put(&w.src("config/a b/größe.toml"), "x = 2");
    w.publish("2");
    b.update(&w.at, &BTreeMap::new(), false, &|_| {}).unwrap();
    assert_eq!(text(&neu.join("config/a b/größe.toml")), "x = 7");
    assert!(transfer(&a, &a, What { worlds: true, settings: true, mods: true, screenshots: true }, &|_| {}).is_err());
}

#[test]
fn pflicht_configs_nur_auf_dem_server() {
    let w = World::new("ordner");
    w.publish("1");
    let s = || Updater { side: Side::Server, ..w.updater() };
    s().update(&w.at, &BTreeMap::new(), false, &|_| {}).unwrap();
    put(&w.dir("config/pflicht.toml"), "p = 9");
    put(&w.src("config/pflicht.toml"), "p = 2");
    w.publish("2");
    assert_eq!(s().update(&w.at, &BTreeMap::new(), false, &|_| {}).unwrap().conflicts, ["config/pflicht.toml"]);
    assert_eq!(text(&w.dir("config/pflicht.toml")), "p = 2");
}

#[cfg(target_os = "linux")]
#[test]
fn laufendes_minecraft_wird_nicht_angefasst() {
    let w = World::new("ordner");
    w.publish("1");
    let java = w.tmp.path().join("java");
    // bash wartet auf eine Eingabe. Kopien von sleep starten je nach coreutils nicht unter fremdem Namen.
    fs::copy("/bin/bash", &java).unwrap();
    let mut c = std::process::Command::new(&java).args(["-c", "read x"]).stdin(std::process::Stdio::piped()).current_dir(w.dir("")).spawn().unwrap();
    std::thread::sleep(Duration::from_millis(200));
    assert!(c.try_wait().unwrap().is_none(), "Testprogramm läuft nicht");
    let e = w.update();
    c.kill().unwrap();
    c.wait().unwrap();
    assert!(e.unwrap_err().to_string().contains("Minecraft läuft noch"));
    assert_eq!(w.update().unwrap().version, "1");
}

/// App ohne Fenster: Ereignisse landen in der Liste
fn app(w: &World, d: &Dirs) -> (App, Arc<Mutex<Vec<Event>>>) {
    let events = Arc::new(Mutex::new(Vec::new()));
    let (e, exe) = (events.clone(), w.tmp.path().join("cli"));
    fs::write(&exe, "programm").unwrap();
    let mut app = App::new(d.clone(), exe, String::new(), Box::new(move |x| e.lock().unwrap().push(x)));
    app.modrinth = w.modrinth.clone();
    app.project = String::new();
    (app, events)
}

fn einladung(w: &World) -> Value {
    json!({"invite": format!("{}#{}", w.quelle().from, w.quelle().keys[0])})
}

fn launcher(a: &App, kind: &str) -> Value {
    let s = a.call("state", json!({})).unwrap();
    s["launchers"].as_array().unwrap().iter().find(|l| l["kind"] == kind).unwrap().clone()
}

#[test]
fn app_spieler() {
    let w = World::new("ordner");
    w.publish("1");
    let d = w.dirs();
    prism(&d);
    put(&d.data.join("ModrinthApp/app.db"), "");
    let (a, ev) = app(&w, &d);
    assert!(a.call("state", json!({})).unwrap()["source"].is_null());
    for falsch in ["", "https://x.de", "https://x.de#kurz"] {
        assert!(a.call("source", json!({"invite": falsch})).is_err());
    }
    a.call("source", einladung(&w)).unwrap();
    assert_eq!(a.call("state", json!({})).unwrap()["pack"]["version"], "1");

    // Einrichten in zwei Launchern: Prism sofort, Modrinth wartet auf den Import
    let ids = json!({"ids": [launcher(&a, "prism")["id"], launcher(&a, "modrinth")["id"]]});
    let r = a.call("setup", ids).unwrap();
    let file = PathBuf::from(r["import"][0]["file"].as_str().unwrap());
    let p = launcher(&a, "prism");
    assert_eq!((&p["used"], &p["default"], &p["version"]), (&json!(true), &json!(true), &json!("1")));
    a.tick();
    assert_eq!(a.call("state", json!({})).unwrap()["pending"].as_array().unwrap().len(), 1);
    let mut z = zip::ZipArchive::new(fs::File::open(file).unwrap()).unwrap();
    let marker = std::io::read_to_string(z.by_name("overrides/psychose-updater.json").unwrap()).unwrap();
    put(&d.data.join("ModrinthApp/profiles/Psychose/psychose-updater.json"), &marker);
    a.tick(); // erkennt den Import ohne weiteres Zutun
    let s = a.call("state", json!({})).unwrap();
    assert!(s["pending"].as_array().unwrap().is_empty() && s["job"].is_null());
    let m = launcher(&a, "modrinth");
    assert!(m["used"] == true && a.call("mods", json!({})).unwrap().as_array().unwrap().iter().all(|m| m["own"] == false));
    // Die Starthilfe liegt in jedem Launcher
    let inst = d.data.join("ModrinthApp/profiles/Psychose");
    assert!(inst.join(HELPER_FILE).is_file() && Path::new(&text(&inst.join(".psychose/start"))).is_file());
    assert!(Path::new(p["dir"].as_str().unwrap()).join(HELPER_FILE).is_file());

    // Update kommt von selbst, in beiden Launchern, mit Benachrichtigung und Verlauf
    fs::remove_file(w.src("mods/create-1.jar")).unwrap();
    w.jar("create-2.jar", "Create", "2");
    w.publish("2");
    ev.lock().unwrap().clear();
    a.refresh();
    assert_eq!((&launcher(&a, "prism")["version"], &launcher(&a, "modrinth")["version"]), (&json!("2"), &json!("2")));
    let events = ev.lock().unwrap().clone();
    assert!(events.iter().any(|e| matches!(e, Event::Notice { title, text } if title.contains("Version 2") && text.contains("2 Launchern"))));
    assert!(events.iter().any(|e| matches!(e, Event::Step { text, .. } if text.starts_with("Prism Launcher: "))));
    let h = a.call("history", json!({})).unwrap();
    assert!(h[0]["title"] == "Version 2 installiert" && h[0]["lines"].as_array().unwrap().contains(&json!("Neu: mods/create-2.jar")), "{h}");
    // Nichts Neues: keine Aufgabe, keine Benachrichtigung, kein Eintrag
    ev.lock().unwrap().clear();
    a.refresh();
    assert!(ev.lock().unwrap().iter().all(|e| matches!(e, Event::Changed)));
    assert_eq!(a.call("history", json!({})).unwrap().as_array().unwrap().len(), h.as_array().unwrap().len());

    // Zurück, bleibt dort, und wieder vor
    a.call("rollback", json!({})).unwrap();
    a.refresh();
    let p = launcher(&a, "prism");
    assert_eq!((&p["version"], &p["skipped"]), (&json!("1"), &json!(true)));
    a.call("repair", json!({})).unwrap();
    assert_eq!(launcher(&a, "prism")["version"], "2");

    // Eigene Mod: hinzufügen, aus, an, fremde Pfade abgelehnt
    let jar = w.tmp.path().join("meine.jar");
    fs::write(&jar, w.mod_jar("", "", "meine", "1")).unwrap();
    a.call("own_add", json!({"files": [jar]})).unwrap();
    assert!(a.call("own_add", json!({"files": [jar]})).is_err());
    let own = |on: bool| {
        let m = a.call("mods", json!({})).unwrap();
        let m = m.as_array().unwrap().iter().find(|m| m["own"] == true).unwrap().clone();
        assert_eq!(m["on"], on);
        m["path"].as_str().unwrap().to_string()
    };
    a.call("own_toggle", json!({"path": own(true), "on": false})).unwrap();
    a.call("own_toggle", json!({"path": own(false), "on": true})).unwrap();
    assert!(own(true).ends_with(".jar"));
    for p in ["mods/create-2.jar", "../x.jar", "config/x.jar"] {
        assert!(a.call("own_toggle", json!({"path": p, "on": false})).is_err(), "{p}");
    }

    // Offline: Anzeige statt Absturz, installierte Version bleibt
    fs::rename(w.root().join("latest.json"), w.root().join("weg")).unwrap();
    a.refresh();
    assert!(a.call("state", json!({})).unwrap()["offline"].is_string());
    fs::rename(w.root().join("weg"), w.root().join("latest.json")).unwrap();
    a.refresh();
    assert!(a.call("state", json!({})).unwrap()["offline"].is_null());

    // Nicht mehr nutzen
    a.call("drop", json!({"id": launcher(&a, "modrinth")["id"]})).unwrap();
    assert_eq!(launcher(&a, "modrinth")["used"], false);
    assert!(inst.join("mods/create-2.jar").exists() && !inst.join(HELPER_FILE).exists());
}

/// Ein Umzug, der einen Import braucht, geht nach dem Import von selbst weiter.
#[test]
fn app_umzug_mit_import() {
    let w = World::new("ordner");
    w.publish("1");
    let d = w.dirs();
    prism(&d);
    put(&d.data.join("ModrinthApp/app.db"), "");
    let (a, _) = app(&w, &d);
    a.call("source", einladung(&w)).unwrap();
    let von = launcher(&a, "prism")["id"].clone();
    a.call("setup", json!({"ids": [von]})).unwrap();
    let alt = PathBuf::from(launcher(&a, "prism")["dir"].as_str().unwrap());
    put(&alt.join("options.txt"), "tasten");
    let what = json!({"worlds": true, "settings": true, "mods": true, "screenshots": true});
    let r = a.call("move", json!({"from": von, "to": launcher(&a, "modrinth")["id"], "what": what, "keep": false})).unwrap();
    assert!(r["import"][0]["file"].is_string());
    let id = a.call("state", json!({})).unwrap()["pending"][0]["id"].clone();
    let neu = d.data.join("ModrinthApp/profiles/Psychose");
    put(&neu.join("psychose-updater.json"), &json!({"id": id}).to_string());
    a.tick();
    assert_eq!(text(&neu.join("options.txt")), "tasten");
    assert_eq!((&launcher(&a, "modrinth")["default"], &launcher(&a, "prism")["used"]), (&json!(true), &json!(false)));
}

#[test]
fn app_admin() {
    let w = World::new("ordner");
    let d = w.dirs();
    prism(&d);
    let inst = d.data.join("PrismLauncher/instances/Dev");
    let quelle = inst.join("minecraft");
    for f in ["create-1.jar", "sodium-1.jar"] {
        fs::create_dir_all(quelle.join("mods")).unwrap();
        fs::copy(w.src("mods").join(f), quelle.join("mods").join(f)).unwrap();
    }
    put(&quelle.join("config/a.toml"), "a = 1");
    put(&inst.join("mmc-pack.json"), r#"{"components":[{"uid":"net.minecraft","version":"1.21.1"},{"uid":"net.neoforged","version":"21.1.211"}]}"#);
    let (a, _) = app(&w, &d);
    let go = |c: &str, v: Value| a.call(c, v);
    // Ohne Schlüssel und ohne Code geht nichts
    assert!(go("admin_status", json!({})).is_err() && go("admin_compare", json!({})).is_err());
    assert_eq!(go("admin_unlock", json!({"code": "1234"})).unwrap()["missing"], true);
    assert!(go("admin_create", json!({"code": "kurz"})).is_err());
    go("admin_create", json!({"code": "lang genug"})).unwrap();
    go("admin_lock", json!({})).unwrap();
    for _ in 0..3 {
        assert!(go("admin_unlock", json!({"code": "falsch"})).unwrap_err().to_string().contains("stimmt nicht"));
    }
    assert!(go("admin_unlock", json!({"code": "lang genug"})).unwrap_err().to_string().contains("Zu viele"));
    let (a, _) = app(&w, &d);
    let go = |c: &str, v: Value| a.call(c, v);
    go("admin_unlock", json!({"code": "lang genug"})).unwrap();

    // Instanz und Versionen werden selbst gefunden
    let s = go("admin_status", json!({})).unwrap();
    assert_eq!((Path::new(s["source"].as_str().unwrap()), &s["neoforge"]), (quelle.as_path(), &json!("21.1.211")));
    go("admin_config", json!({"to": w.quelle().from, "token": "geheimer-zugang", "folder": w.root()})).unwrap();
    let zugang = fs::read_to_string(d.app.join("admin/zugang.txt")).unwrap();
    assert!(!zugang.contains("geheimer") && go("admin_status", json!({})).unwrap()["token"] == true);

    // Unbekannte Mod führt zu einer Frage statt zu einem Fehler
    fs::write(quelle.join("mods/privat-1.jar"), "privat").unwrap();
    assert_eq!(go("admin_compare", json!({})).unwrap()["unknown"], json!(["privat-1.jar"]));
    go("admin_rule", json!({"file": "privat-1.jar", "action": "ignore"})).unwrap();
    assert!(go("admin_publish", json!({"version": "1.0", "notes": ""})).is_err(), "ohne Vergleich");
    let c = go("admin_compare", json!({})).unwrap();
    assert!(c["next"] == "1.0" && c["changes"].as_array().unwrap().len() == 3, "{c}");
    // Zwischen Vergleich und Veröffentlichen geändert
    fs::remove_file(quelle.join("mods/sodium-1.jar")).unwrap();
    assert!(go("admin_publish", json!({"version": "1.0", "notes": "Los"})).unwrap_err().to_string().contains("geändert"));
    assert!(!w.root().join("latest.json").exists());
    go("admin_compare", json!({})).unwrap();
    go("admin_publish", json!({"version": "1.0", "notes": "Los"})).unwrap();
    assert_eq!(go("admin_compare", json!({})).unwrap()["unchanged"], true);

    // Nur NeoForge geändert ist auch eine Änderung
    put(&inst.join("mmc-pack.json"), r#"{"components":[{"uid":"net.minecraft","version":"1.21.1"},{"uid":"net.neoforged","version":"21.1.212"}]}"#);
    go("admin_status", json!({})).unwrap();
    let c = go("admin_compare", json!({})).unwrap();
    assert_eq!((&c["next"], &c["changes"][0]["text"]), (&json!("1.1"), &json!("NeoForge 21.1.211 auf 21.1.212")));

    // Mit der Einladung kann ein Spieler einrichten
    a.tick();
    let s = go("state", json!({})).unwrap();
    assert_eq!(s["pack"]["changelog"][0]["notes"], "Los");
    let invite = go("admin_status", json!({})).unwrap()["invite"].clone();
    let w2 = World::new("ordner");
    let (b, _) = app(&w2, &w2.dirs());
    b.call("source", json!({"invite": invite})).unwrap();
}

/// Neustart nur, wenn NeoForge etwas schon geladen hat, das ersetzt wurde.
#[test]
fn neustart_nur_wenn_noetig() {
    let w = World::new("ordner");
    w.publish("1");
    w.update().unwrap();
    fs::remove_file(w.src("mods/create-1.jar")).unwrap();
    w.jar("create-2.jar", "Create", "2");
    w.publish("2");
    let r = w.update().unwrap();
    let neo = r.versions["neoforge"].clone();
    assert!(!w.updater().needs_restart(&r, &neo) && w.updater().needs_restart(&r, "20.0"));
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    z.start_file("META-INF/services/net.neoforged.neoforgespi.earlywindow.GraphicsBootstrapper", zip::write::SimpleFileOptions::default()).unwrap();
    let jar = z.finish().unwrap().into_inner();
    let path = r.added.iter().find(|p| p.contains("create-2")).unwrap();
    fs::write(w.dir(path), jar).unwrap();
    assert!(w.updater().needs_restart(&r, &neo));
    let r = w.update().unwrap();
    assert!(r.current && !w.updater().needs_restart(&r, "20.0"));
}

/// Minecraft stürzt ab: Ursache finden, Bericht zeigen, senden, beim Admin lesen und abhaken.
#[test]
fn absturz_und_bericht() {
    let w = World::new("server");
    w.publish("1");
    let d = w.dirs();
    put(&d.data.join("ModrinthApp/app.db"), "");
    let inst = d.data.join("ModrinthApp/profiles/Psychose");
    let (a, ev) = app(&w, &d);
    a.call("source", einladung(&w)).unwrap();
    a.call("setup", json!({"ids": [launcher(&a, "modrinth")["id"]]})).unwrap();
    let id = a.call("state", json!({})).unwrap()["pending"][0]["id"].clone();
    put(&inst.join("psychose-updater.json"), &json!({"id": id}).to_string());
    a.tick();
    a.tick(); // merkt sich den Stand vor dem Spielen
    assert_eq!(a.call("state", json!({})).unwrap()["problems"], json!([]));

    // Der Spieler hat eine eigene Mod, die abstürzt. Eine Datei des Packs fehlt außerdem.
    fs::write(inst.join("mods/meine.jar"), w.mod_jar("", "", "meine", "1")).unwrap();
    fs::remove_file(inst.join("mods/create-1.jar")).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(20));
    let user = d.home.join("geheim");
    put(&inst.join("crash-reports/crash-1.txt"), &format!("---- Minecraft Crash Report ----\nDescription: Rendering\n{}\n--accessToken abcdef\n\tat TRANSFORMER/meine@1/x.Y.z(Y.java:2)\n", user.display()));
    a.tick();
    let p = a.call("state", json!({})).unwrap()["problems"][0].clone();
    assert!(p["source"] == "minecraft" && p["fix"] == json!({"do": "disable", "path": "mods/meine.jar"}), "{p}");
    assert!(inst.join("mods/create-1.jar").exists() && p["help"].as_str().unwrap().contains("1 beschädigte"));
    assert!(ev.lock().unwrap().iter().any(|e| matches!(e, Event::Notice { title, .. } if title == "Minecraft ist abgestürzt")));

    let t = a.call("report", json!({"id": p["id"], "name": "Mia", "note": "beim Fliegen"})).unwrap()["text"].as_str().unwrap().to_string();
    for x in ["Von: Mia", "beim Fliegen", "Eigene Mods: meine.jar", "Version des Packs: 1", "TRANSFORMER/meine"] {
        assert!(t.contains(x), "{x} fehlt: {t}");
    }
    assert!(!t.contains("abcdef") && !t.contains(d.home.to_str().unwrap()), "{t}");
    assert_eq!(a.call("report", json!({"id": p["id"], "text": t})).unwrap()["sent"], true);
    assert_eq!(a.call("state", json!({})).unwrap()["problems"][0]["sent"], true);

    // Öffentlich ist davon nichts
    let base = w.quelle().from;
    let get = |u: String, auth: &str| psychose::http::send(psychose::http::Method::Get, &u, &[("authorization", auth)], &[]).unwrap().0;
    let file = fs::read_dir(w.root().join("berichte")).unwrap().next().unwrap().unwrap().file_name().into_string().unwrap();
    assert_eq!(get(format!("{base}/berichte"), "Bearer falsch"), 401);
    assert_eq!(get(format!("{base}/berichte/{}", file.trim_end_matches(".txt")), ""), 401);
    assert_ne!(get(format!("{base}/berichte/../latest.json"), &format!("Bearer {TOKEN}")), 500);
    a.call("admin_create", json!({"code": "lang genug"})).unwrap();
    a.call("admin_config", json!({"to": base, "token": TOKEN})).unwrap();
    let l = a.call("admin_reports", json!({})).unwrap()["list"][0].clone();
    assert_eq!((&l["title"], &l["from"]), (&json!("Minecraft ist abgestürzt"), &json!("Mia")));
    assert!(a.call("admin_report", json!({"id": l["id"]})).unwrap()["text"].as_str().unwrap().contains("beim Fliegen"));
    a.call("admin_report_done", json!({"id": l["id"]})).unwrap();
    assert_eq!(a.call("admin_reports", json!({})).unwrap()["list"], json!([]));

    a.call("problem_fix", json!({"id": p["id"]})).unwrap();
    assert!(inst.join("mods/meine.jar.disabled").exists() && a.call("state", json!({})).unwrap()["problems"] == json!([]));
}

/// Ohne Server gibt es den Bericht als Datei. Fehler verschwinden, sobald es wieder klappt.
#[test]
fn fehler_erklaeren_und_vergessen() {
    let w = World::new("ordner");
    w.publish("1");
    let d = w.dirs();
    prism(&d);
    let (a, _) = app(&w, &d);
    a.call("source", einladung(&w)).unwrap();
    a.call("setup", json!({"ids": [launcher(&a, "prism")["id"]]})).unwrap();
    let dir = PathBuf::from(launcher(&a, "prism")["dir"].as_str().unwrap());
    // Ein Ordner blockiert den Namen der neuen Mod
    w.jar("neu-1.jar", "Neu", "neu");
    w.publish("2");
    fs::create_dir_all(dir.join("mods/neu-1.jar")).unwrap();
    a.refresh();
    let p = a.call("state", json!({})).unwrap()["problems"].clone();
    assert!(p.as_array().unwrap().len() == 1 && p[0]["detail"].as_str().unwrap().contains("keine normale Datei"), "{p}");
    a.refresh(); // dasselbe Problem nicht doppelt
    let h = a.call("history", json!({})).unwrap();
    assert_eq!(h.as_array().unwrap().iter().filter(|e| e["error"] == true).count(), 1);
    fs::remove_dir(dir.join("mods/neu-1.jar")).unwrap();
    a.refresh();
    assert_eq!((a.call("state", json!({})).unwrap()["problems"].clone(), launcher(&a, "prism")["version"].clone()), (json!([]), json!("2")));

    a.call("ui_error", json!({"text": "x is undefined"})).unwrap();
    let p = a.call("state", json!({})).unwrap()["problems"][0].clone();
    fs::rename(w.root(), w.root().with_extension("weg")).unwrap();
    fs::write(w.root(), "").unwrap(); // der Server kann nichts speichern
    let r = a.call("report", json!({"id": p["id"], "text": "Bericht"})).unwrap();
    assert!(r["sent"] == false && text(Path::new(r["file"].as_str().unwrap())) == "Bericht", "{r}");
}

/// Hinweis nur bei Mods, die Client und Server brauchen. Gesperrt wird nichts.
#[test]
fn version_passt_zum_server() {
    use psychose::gameserver::{Running, announce};
    let w = World::new("server");
    w.publish("1");
    let d = w.dirs();
    prism(&d);
    let (a, ev) = app(&w, &d);
    a.call("source", einladung(&w)).unwrap();
    a.call("setup", json!({"ids": [launcher(&a, "prism")["id"]]})).unwrap();
    let base = w.quelle().from;
    let wrong = || launcher(&a, "prism")["mismatch"].as_str().unwrap_or("").to_string();
    let server = Updater { dir: w.tmp.path().join("mc"), side: Side::Server, ..w.updater() };
    fs::create_dir_all(&server.dir).unwrap();
    let restart = || {
        server.update(&w.at, &BTreeMap::new(), false, &|_| {}).unwrap();
        let s = server.state().unwrap().unwrap();
        let run = Running { version: s.version, sequence: s.sequence, mods: s.shared };
        assert!(announce(&base, "falsch", &run).is_err());
        announce(&base, TOKEN, &run).unwrap();
    };
    a.refresh();
    assert_eq!(wrong(), "", "ohne Meldung gilt die neueste Version");
    restart();

    // Nur eine Config ist neu: kein Hinweis, obwohl der Server noch Version 1 hat
    put(&w.src("config/neu.toml"), "a = 1");
    w.publish("2");
    a.refresh();
    assert_eq!((&launcher(&a, "prism")["version"], wrong().as_str()), (&json!("2"), ""));

    // Eine gemeinsame Mod ist neu: Hinweis mit Namen, nur eine Benachrichtigung
    fs::remove_file(w.src("mods/create-1.jar")).unwrap();
    w.jar("create-2.jar", "Create", "2");
    w.publish("3");
    a.refresh();
    a.refresh();
    let t = wrong();
    assert!(t.contains("Create (du 2, Server 1)") && t.contains("Einzelspieler geht") && t.contains("Der Server braucht"), "{t}");
    assert_eq!(ev.lock().unwrap().iter().filter(|e| matches!(e, Event::Notice { title, .. } if title.contains("passen nicht"))).count(), 1);
    restart();
    a.refresh();
    assert_eq!(wrong(), "");

    // Der Spieler geht zurück
    a.call("rollback", json!({})).unwrap();
    a.refresh();
    assert!(wrong().contains("Mit dem Update passt es wieder"), "{}", wrong());
    a.call("repair", json!({})).unwrap();
    assert_eq!(wrong(), "");
}

/// Server aus den Regeln: steht nach der ersten Einrichtung in der Serverliste, Status kommt direkt vom Server.
#[test]
fn server_eingetragen_und_status() {
    use psychose::status::ask;
    use std::io::{Read, Write};
    let mc = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let at = mc.local_addr().unwrap().to_string();
    std::thread::spawn(move || {
        for s in mc.incoming() {
            let mut s = s.unwrap();
            let mut b = [0; 64];
            // Handshake mit Status-Anfrage, wie ihn 1.21.1 schickt
            let n = s.read(&mut b).unwrap();
            assert_eq!((b[1], &b[n - 3..n]), (0, &[1, 1, 0][..]));
            let text = r#"{"version":{"name":"1.21.1"},"players":{"max":20,"online":2,"sample":[{"name":"Mia"},{"name":""}]}}"#;
            let body = [&[0, text.len() as u8][..], text.as_bytes()].concat();
            s.write_all(&[&[body.len() as u8][..], &body].concat()).unwrap();
        }
    });
    let mut w = World::new("server");
    w.game.address = at.clone();
    w.game.restarts = vec!["04:00".into(), "16:00".into()];
    w.publish("1");
    let d = w.dirs();
    prism(&d);
    let (a, _) = app(&w, &d);
    a.call("source", einladung(&w)).unwrap();
    a.call("setup", json!({"ids": [launcher(&a, "prism")["id"]]})).unwrap();
    let list = Path::new(launcher(&a, "prism")["dir"].as_str().unwrap()).join("servers.dat");
    let has = |s: &str| fs::read(&list).unwrap().windows(s.len()).any(|x| x == s.as_bytes());
    assert!(has(&at) && has("Psychose"));
    let s = a.call("server", json!({})).unwrap();
    assert_eq!((&s["status"]["online"], &s["status"]["names"], &s["restarts"][1]), (&json!(2), &json!(["Mia"]), &json!("16:00")));

    // Neue Adresse ersetzt die alte. Gelöscht vom Spieler bleibt gelöscht.
    w.game.address = "neu.example.de".into();
    let p = w.publish("2");
    assert!(p.changes.iter().any(|c| c.text == "Serveradresse: neu.example.de"));
    a.refresh();
    assert!(has("neu.example.de") && !has(&at));
    fs::remove_file(&list).unwrap();
    w.jar("neu-1.jar", "Neu", "1");
    w.publish("3");
    a.refresh();
    assert!(!list.exists());
    let tot = ask("127.0.0.1:1", std::time::Duration::from_secs(1));
    assert!(tot.is_err() && ask("böse adresse", std::time::Duration::from_secs(1)).is_err());
}

/// Der Admin verteilt eine neue App, die Spieler laden sie geprüft. Nach einem Fehlschlag gibt es keine Endlosschleife.
#[test]
fn app_erneuert_sich() {
    use psychose::appupdate::replace;
    let w = World::new("server");
    w.publish("1");
    let d = w.dirs();
    let (mut a, ev) = app(&w, &d);
    a.package = Some("linux".into());
    a.version = "0.1.0".into();
    let datei = |v: &str, inhalt: &[u8]| {
        let p = w.tmp.path().join(format!("Psychose Updater_{v}_amd64.AppImage"));
        fs::write(&p, [b"\x7fELF", inhalt].concat()).unwrap();
        p
    };
    let verteile = |v: &str, inhalt: &[u8]| {
        let (r, files) = psychose::appupdate::prepare(&[datei(v, inhalt)], None, 1).unwrap();
        w.target().upload(&files, ("app.json", &sign::seal(&r, &w.key).unwrap()), "App", &|_| {})
    };
    a.call("source", einladung(&w)).unwrap();
    let stand = |a: &App| a.call("state", json!({})).unwrap()["app_update"].clone();
    a.refresh();
    assert!(stand(&a).is_null() && !a.app_waiting());

    verteile("0.2.0", b"neu").unwrap();
    assert!(verteile("0.2.0", b"anders").is_err() && verteile("0.1.9", b"alt").is_err(), "nur neuere Versionen");
    a.refresh();
    assert!(a.app_waiting() && stand(&a)["version"] == "0.2.0", "{:?}", ev.lock().unwrap());
    let (neu, _) = a.take_app().unwrap();
    let ich = w.tmp.path().join("ich.AppImage");
    fs::write(&ich, "alt").unwrap();
    replace(&neu, &ich).unwrap();
    assert_eq!(fs::read(&ich).unwrap(), b"\x7fELFneu");

    // Läuft danach immer noch die alte Version, wird nur noch auf Wunsch installiert
    a.refresh();
    assert!(!a.app_waiting() && stand(&a)["failed"] == true);
    a.version = "0.2.0".into();
    a.start();
    a.refresh();
    assert!(stand(&a).is_null());

    // Veränderte Datei auf dem Server fällt auf
    verteile("0.3.0", b"drei").unwrap();
    let dir = fs::read_dir(w.root().join("app")).unwrap().flatten().find(|e| e.file_name().to_string_lossy().starts_with("0.3.0")).unwrap().path();
    fs::write(dir.join("Psychose-Updater-0.3.0.AppImage"), b"\x7fELFfuenf").unwrap();
    a.refresh();
    assert!(!a.app_waiting() && stand(&a).is_null());
    // Fremde Unterschrift auch
    let (r, _) = psychose::appupdate::prepare(&[datei("0.4.0", b"x")], None, 1).unwrap();
    fs::write(w.root().join("app.json"), sign::seal(&r, &SigningKey::from_bytes(&[9; 32])).unwrap()).unwrap();
    a.refresh();
    assert!(!a.app_waiting());
}

/// Veröffentlichen meldet sich in Discord, ein Ausfall dort hält nichts auf. Dazu App verteilen und Feedback.
#[test]
fn admin_discord_app_und_feedback() {
    let w = World::new("ordner");
    let d = w.dirs();
    let (a, _) = app(&w, &d);
    let hook = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let url = format!("http://{}/api/webhooks/1/geheim", hook.server_addr().to_ip().unwrap());
    let got = Arc::new(Mutex::new(Vec::<Value>::new()));
    let g = got.clone();
    std::thread::spawn(move || {
        for mut rq in hook.incoming_requests() {
            g.lock().unwrap().push(serde_json::from_reader(rq.as_reader()).unwrap());
            let code = if g.lock().unwrap().len() == 1 { 204 } else { 404 };
            rq.respond(tiny_http::Response::empty(code)).unwrap();
        }
    });
    let go = |n: &str, v: Value| a.call(&format!("admin_{n}"), v);
    go("create", json!({"code": "lang genug"})).unwrap();
    assert!(go("config", json!({"discord": "https://example.com/x"})).is_err());
    go("config", json!({"source": w.src(""), "to": w.quelle().from, "folder": w.root(), "minecraft": "1.21.1", "neoforge": "21.1.200", "discord": url})).unwrap();
    assert_eq!(go("status", json!({})).unwrap()["discord"], true);
    for e in walk_text(&d.app) {
        assert!(!e.contains("geheim"), "Webhook steht offen in einer Datei");
    }
    for f in ["eigene.jar", "social-credit-2.jar"] {
        go("rule", json!({"file": f, "action": "ignore"})).unwrap();
    }
    let vor = |v: &str| {
        let c = go("compare", json!({})).unwrap();
        assert!(c["changes"].is_array(), "{c}");
        go("publish", json!({"version": v, "notes": "Hallo @everyone"})).unwrap()
    };
    assert!(vor("1")["discord"].is_null());
    let m = got.lock().unwrap()[0].clone();
    assert!(m["content"].as_str().unwrap().contains("Psychose 1 ist da") && m["allowed_mentions"]["parse"] == json!([]), "{m}");
    w.jar("neu-1.jar", "Neu", "1");
    assert!(vor("2")["discord"].as_str().unwrap().contains("nicht mehr"));

    assert!(go("app", json!({})).unwrap().is_null());
    let exe = w.tmp.path().join("Psychose Updater_0.2.0_x64-setup.exe");
    fs::write(&exe, "kein Programm").unwrap();
    assert!(go("app_publish", json!({"files": [exe]})).is_err());
    fs::write(&exe, "MZ Programm").unwrap();
    go("app_publish", json!({"files": [exe]})).unwrap();
    assert!(go("app_publish", json!({"files": [exe]})).unwrap_err().to_string().contains("nicht neuer"));
    let s = go("app", json!({})).unwrap();
    let link = s["links"]["windows"].as_str().unwrap();
    assert_eq!((psychose::http::get(link, 100).unwrap(), &s["version"]), (b"MZ Programm".to_vec(), &json!("0.2.0")));

    let f = json!({"topic": "Server", "kind": "wish", "name": "Mia", "note": "Mehr Schafe\nbitte"});
    let t = a.call("feedback", f.clone()).unwrap()["text"].clone();
    assert!(t.as_str().unwrap().starts_with("Server, Wunsch: Mehr Schafe\n"), "{t}");
    let mut v = f.clone();
    v["text"] = t;
    assert_eq!(a.call("feedback", v).unwrap()["sent"], true);
    go("config", json!({"token": TOKEN})).unwrap();
    let l = go("reports", json!({})).unwrap()["list"][0].clone();
    assert_eq!((&l["title"], &l["from"]), (&json!("Server, Wunsch: Mehr Schafe"), &json!("Mia")));
    let mut v = f;
    v["topic"] = "Quatsch".into();
    assert!(a.call("feedback", v).is_err());
}

fn walk_text(d: &Path) -> Vec<String> {
    fs::read_dir(d).unwrap().flatten().flat_map(|e| if e.path().is_dir() { walk_text(&e.path()) } else { vec![String::from_utf8_lossy(&fs::read(e.path()).unwrap()).into_owned()] }).collect()
}

/// Feedback geht über den Minecraft-Port, auch wenn das Pack auf einem Webserver ohne Annahme liegt. Ohne Briefkasten bleibt die Datei.
#[test]
fn feedback_ueber_den_minecraft_port() {
    use std::io::{Read, Write};
    let mut w = World::new("ordner");
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    w.game.address = l.local_addr().unwrap().to_string();
    w.publish("1");
    let d = w.dirs();
    prism(&d);
    let (a, _) = app(&w, &d);
    // Webserver, der nur Dateien ausliefert
    let web = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let base = format!("http://{}", web.server_addr());
    let dir = w.folder.clone().unwrap();
    std::thread::spawn(move || {
        for r in web.incoming_requests() {
            let f = fs::read(dir.join(r.url().trim_start_matches('/'))).ok().filter(|_| *r.method() == tiny_http::Method::Get);
            let code = if f.is_some() { 200 } else { 404 };
            let _ = r.respond(tiny_http::Response::from_data(f.unwrap_or_default()).with_status_code(code));
        }
    });
    a.call("source", json!({"invite": format!("{base}#{}", w.quelle().keys[0])})).unwrap();
    let got = Arc::new(Mutex::new((true, Vec::<Vec<u8>>::new())));
    let g = got.clone();
    std::thread::spawn(move || {
        for s in l.incoming() {
            let mut s = s.unwrap();
            let mut packet = || {
                let (mut n, mut b) = (0usize, [0u8]);
                for i in 0..3 {
                    s.read_exact(&mut b).ok()?;
                    n |= usize::from(b[0] & 0x7f) << (7 * i);
                    if b[0] < 0x80 { break }
                }
                let mut p = vec![0; n];
                s.read_exact(&mut p).ok()?;
                Some(p)
            };
            let (Some(hello), Some(p)) = (packet(), packet()) else { continue };
            assert_eq!((hello[0], *hello.last().unwrap()), (0, 1), "beginnt nicht wie Minecraft");
            // Minecraft selbst trennt bei unbekannten Paketen
            if p[0] == 0x50 && g.lock().unwrap().0 {
                if p[5] == 2 {
                    g.lock().unwrap().1.push(p);
                }
                s.write_all(&[2, 0x50, 0]).unwrap();
            }
        }
    });
    let f = json!({"topic": "Server", "kind": "wish", "text": "Server, Wunsch: Schafe"});
    a.call("feedback", f.clone()).map(|r| assert_eq!(r["sent"], true, "{r}")).unwrap();
    let p = got.lock().unwrap().1.remove(0);
    assert!(p.starts_with(b"\x50PSY1\x02") && !p.windows(6).any(|x| x == b"Schafe"), "unverschlüsselt");
    got.lock().unwrap().0 = false;
    let r = a.call("feedback", f).unwrap();
    assert!(r["sent"] == false && Path::new(r["file"].as_str().unwrap()).is_file(), "{r}");
}

#[test]
fn feedback_grenzen() {
    let w = World::new("ordner");
    let (a, _) = app(&w, &w.dirs());
    let f = |name: &str, note: &str| a.call("feedback", json!({"topic": "Server", "kind": "wish", "name": name, "note": note}));
    assert!(f("", &"x".repeat(2001)).unwrap_err().to_string().contains("höchstens 2000"));
    assert!(f(&"x".repeat(41), "hallo").is_err());
    let t = f("Mia\nUrsache: falsch", "<script>alert(1)</script>\u{202e}\u{1b}[2J").unwrap()["text"].as_str().unwrap().to_string();
    assert!(t.contains("Von: Mia Ursache: falsch\n") && !t.contains(['\u{202e}', '\u{1b}']), "{t}");
    assert!(a.call("feedback", json!({"topic": "Server", "kind": "wish", "text": "x".repeat(600 << 10)})).unwrap_err().to_string().contains("zu groß"));
}

fn mrpack(files: Value, neo: &str, over: &[(&str, &[u8])]) -> Vec<u8> {
    mrpack_version("x", files, neo, over)
}

fn mrpack_version(version: &str, files: Value, neo: &str, over: &[(&str, &[u8])]) -> Vec<u8> {
    use std::io::Write;
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let o = zip::write::SimpleFileOptions::default();
    z.start_file("modrinth.index.json", o).unwrap();
    z.write_all(json!({"formatVersion": 1, "game": "minecraft", "versionId": version, "name": "P", "files": files, "dependencies": {"minecraft": "1.21.1", neo: "21.1.200"}}).to_string().as_bytes()).unwrap();
    for (n, b) in over {
        z.start_file(*n, o).unwrap();
        z.write_all(b).unwrap();
    }
    z.finish().unwrap().into_inner()
}

/// Der Admin lädt eine .mrpack-Datei als Release hoch, Client und Server holen sie sich. Alles Weitere steckt im Modpack.
#[test]
fn modpack_als_release() {
    let w = World::new("ordner");
    let hash = |c: &str| digest("sha512", c.as_bytes()).unwrap();
    let file = |p: &str, c: &str, server: &str| json!({"path": format!("mods/{p}"), "hashes": {"sha512": hash(c)}, "env": {"client": "required", "server": server}, "downloads": [format!("{}/cdn/{}", w.modrinth, hash(c))]});
    let own = w.mod_jar("eigene.jar", "", "eigene", "1");
    let list = Arc::new(Mutex::new(Vec::<(Value, Vec<u8>)>::new()));
    let l = list.clone();
    let host = Arc::new(Mutex::new(String::new()));
    let h = host.clone();
    let base = http(move |_, url, _, _| {
        let l = l.lock().unwrap();
        if url == "/releases" {
            return (200, json!(l.iter().map(|x| x.0.clone()).collect::<Vec<_>>()).to_string().into_bytes());
        }
        match url.strip_prefix("/d/").and_then(|n| l.iter().find(|x| x.0["tag_name"] == n)) {
            Some((_, b)) => (200, b.clone()),
            None => (404, vec![]),
        }
    });
    *h.lock().unwrap() = base.clone();
    let release = |tag: &str, day: u32, b: Vec<u8>| {
        let v = json!({"tag_name": tag, "prerelease": true, "published_at": format!("2026-12-{day:02}T10:00:00Z"), "body": format!("Text {tag}"),
            "assets": [{"name": "quelle.txt", "browser_download_url": "x"}, {"name": "Psychose.mrpack", "browser_download_url": format!("{base}/d/{tag}"), "digest": format!("sha256:{}", psychose::util::sha256(&b)), "updated_at": format!("2026-12-{day:02}T10:00:00Z")}]});
        list.lock().unwrap().insert(0, (v, b));
    };
    let servers = b"\x0a\0\0\x09\0\x07servers\x0a\0\0\0\x01\x08\0\x04name\0\x03TGI\x08\0\x02ip\0\x0c127.0.0.1:19\0\0";
    let rules = b"[[mod]]\nmatch = \"eigene*\"\nname = \"Eigene Mod\"\ncategory = \"Selbst\"\n[server]\nrestarts = [\"04:00\"]\nzone = \"UTC\"\naddress = \"\"\n";
    let over: Vec<(&str, &[u8])> = vec![("overrides/mods/eigene.jar", &own), ("overrides/config/a.toml", b"a = 1"), ("overrides/config/seite.toml", b"beide"), ("client-overrides/config/seite.toml", b"client"),
        ("overrides/options.txt", b"weg"), ("overrides/saves/W/level.dat", b"weg"), ("overrides/servers.dat", servers), ("overrides/config/psychose-regeln.toml", rules), ("overrides/mods/.index/x.pw.toml", b"weg")];
    release("v1-alpha", 1, mrpack(json!([file("sodium-1.jar", "sodium 1", "required"), file("create-1.jar", "create 1", "required")]), "neoforge", &over));

    let Location::Releases { list: url, home, .. } = format!("release:{base}").parse().unwrap() else { panic!() };
    let at = Location::Releases { list: url, home, modrinth: w.modrinth.clone() };
    let up = |dir: &str, side| {
        fs::create_dir_all(w.dir(dir)).unwrap();
        Updater { dir: w.dir(dir), cache: w.dir("cache"), side, keys: vec![] }
    };
    let (c, s) = (up("c", Side::Client), up("s", Side::Server));
    let go = |u: &Updater| u.update(&at, &BTreeMap::new(), false, &|_| {}).unwrap();
    let r = go(&c);
    assert_eq!((r.version.as_str(), r.server.as_deref()), ("v1-alpha", Some("127.0.0.1:19")));
    go(&s);
    assert_eq!(text(&w.dir("c/config/seite.toml")), "client");
    assert_eq!(text(&w.dir("s/config/seite.toml")), "beide");
    assert_eq!(fs::read(w.dir("c/mods/eigene.jar")).unwrap(), own);
    assert!(w.dir("c/mods/sodium-1.jar").is_file() && !w.dir("s/mods/sodium-1.jar").exists(), "reine Client-Mod auf dem Server");
    assert!(w.dir("s/mods/create-1.jar").is_file());
    for p in ["options.txt", "saves", "config/psychose-regeln.toml", "mods/.index"] {
        assert!(!w.dir("c").join(p).exists() && !w.dir("s").join(p).exists(), "{p}");
    }
    assert!(go(&c).current);

    // Neue Beta: eigene Config bleibt, Changelog entsteht von selbst
    put(&w.dir("c/config/a.toml"), "a = 2");
    w.jars.lock().unwrap().insert(hash("create 2"), ("Create".into(), "create 2".into()));
    release("v2-beta", 2, mrpack(json!([file("create-2.jar", "create 2", "required")]), "neoforge", &[("overrides/config/a.toml", b"a = 3"), ("overrides/servers.dat", servers)]));
    let r = go(&c);
    assert_eq!((r.version.as_str(), r.kept.len()), ("v2-beta", 1), "{r:?}");
    assert!(!w.dir("c/mods/create-1.jar").exists() && !w.dir("c/mods/eigene.jar").exists());
    let log = at.release(&at.latest(&[]).unwrap(), &w.dir("cache")).unwrap().meta.changelog;
    assert_eq!((log.len(), log[0].notes.as_str(), log[1].version.as_str()), (2, "Text v2-beta", "v1-alpha"));
    let lines: Vec<String> = log[0].changes.iter().map(|c| c.text.clone()).collect();
    assert!(lines.contains(&"Create 1 auf 2".into()) && lines.contains(&"Eigene Mod".into()), "{lines:?}");

    // Falsche Datei: nichts passiert. Gelöschtes Release: das davor gilt wieder.
    release("v3", 3, mrpack(json!([file("create-2.jar", "create 2", "required")]), "forge", &[]));
    assert!(c.update(&at, &BTreeMap::new(), false, &|_| {}).unwrap_err().to_string().contains("NeoForge"));
    release("v3b", 3, mrpack(json!([file("create-2.jar", "create 2", "required")]), "neoforge", &[("overrides/config/neu.toml", b"x")]));
    list.lock().unwrap()[0].1[40] ^= 1;
    assert!(c.update(&at, &BTreeMap::new(), false, &|_| {}).unwrap_err().to_string().contains("Prüfsumme"));
    assert_eq!(c.state().unwrap().unwrap().version, "v2-beta");
    list.lock().unwrap().drain(..3);
    assert_eq!(go(&c).version, "v1-alpha");
    for (bad, what) in [("overrides/config/x.exe", "Programm"), ("server-overrides/server.properties", "Server-Admin"), ("overrides/mods/kein-zip.jar", "keine gültige Mod")] {
        release("v4", 4, mrpack(json!([file("create-2.jar", "create 2", "required")]), "neoforge", &[(bad, b"x")]));
        let e = c.update(&at, &BTreeMap::new(), false, &|_| {}).unwrap_err().to_string();
        assert!(e.contains(what), "{e}");
        list.lock().unwrap().remove(0);
    }
    let mut fremd = file("create-2.jar", "create 2", "required");
    fremd["downloads"] = json!(["https://example.org/a.jar"]);
    release("v4", 4, mrpack(json!([fremd]), "neoforge", &[]));
    assert!(c.update(&at, &BTreeMap::new(), false, &|_| {}).unwrap_err().to_string().contains("nicht von Modrinth"));
    list.lock().unwrap().remove(0);
    for bad in ["overrides/../x", "overrides/config/../../../x", "overrides//tmp/x", "overrides/mods/../../x.jar"] {
        release("v4", 4, mrpack(json!([file("create-2.jar", "create 2", "required")]), "neoforge", &[(bad, b"x")]));
        let _ = c.update(&at, &BTreeMap::new(), false, &|_| {});
        assert!(!w.dir("x").exists() && !w.dir("x.jar").exists() && !w.tmp.path().join("x").exists() && !Path::new("/tmp/x").exists(), "{bad}");
        list.lock().unwrap().remove(0);
    }
}

/// Admin erzeugt Config-Datei und Code, der Spieler schaltet mit dem Code frei.
#[test]
fn einladungscode() {
    let w = World::new("ordner");
    w.publish("1");
    let d = w.dirs();
    prism(&d);
    let (a, _) = app(&w, &d);
    a.call("admin_create", json!({"code": "geheim-geheim"})).unwrap();
    a.call("admin_config", json!({"to": w.quelle().from})).unwrap();
    assert!(a.call("admin_status", json!({})).unwrap()["preset"].is_null());
    a.call("admin_preset", json!({})).unwrap();
    let s = a.call("admin_status", json!({})).unwrap();
    let text = fs::read_to_string(s["preset"]["file"].as_str().unwrap()).unwrap();
    let q = psychose::vorgabe::open(&text, s["preset"]["code"].as_str().unwrap()).unwrap();
    assert_eq!((q.from, q.keys), (w.quelle().from, vec![s["public"].as_str().unwrap().to_string()]));
    // Anderer Speicherort: der alte Code passt nicht mehr dazu
    a.call("admin_config", json!({"to": "release:o/r"})).unwrap();
    let s = a.call("admin_status", json!({})).unwrap();
    assert!(s["preset"].is_null() && s["release"] == true && s["server"].as_str().unwrap().contains("--einladung 'release:o/r#"), "{s}");

    let (mut b, _) = app(&w, &d);
    assert!(b.call("source", json!({"invite": "AAAAA-AAAAA-AAAAA-AAAAA"})).unwrap_err().to_string().contains("kennt das Modpack noch nicht"));
    let (file, code) = psychose::vorgabe::create(einladung(&w)["invite"].as_str().unwrap()).unwrap();
    b.vorgabe = file;
    assert!(b.call("source", json!({"invite": "AAAAA-AAAAA-AAAAA-AAAAA"})).is_err());
    b.call("source", json!({"invite": code})).unwrap();
    assert_eq!(b.call("state", json!({})).unwrap()["source"], w.quelle().from);
}

/// Liste wie bei GitHub: (Tag, [(Name, Inhalt)])
type Datei = (&'static str, Vec<u8>);

fn projekt(list: Vec<(&'static str, Vec<Datei>)>) -> String {
    let host = Arc::new(Mutex::new(String::new()));
    let h = host.clone();
    let base = http(move |_, url, _, _| {
        let h = h.lock().unwrap();
        if url == "/releases" {
            let all: Vec<Value> = list.iter().map(|(t, f)| json!({"tag_name": t, "assets": f.iter().map(|(n, b)| json!({"name": n, "size": b.len(),
                "browser_download_url": format!("{h}/{t}/{n}"), "digest": format!("sha256:{}", psychose::util::sha256(b))})).collect::<Vec<_>>()})).collect();
            return (200, json!(all).to_string().into_bytes());
        }
        match list.iter().flat_map(|(t, f)| f.iter().map(move |(n, b)| (format!("/{t}/{n}"), b))).find(|x| x.0 == url) {
            Some((_, b)) => (200, b.clone()),
            None => (404, vec![]),
        }
    });
    *host.lock().unwrap() = base.clone();
    format!("{base}/releases")
}

#[test]
fn app_erneuert_sich_aus_den_releases() {
    let w = World::new("ordner");
    w.publish("1");
    let (mut a, _) = app(&w, &w.dirs());
    a.version = "0.1.0".into();
    a.project = projekt(vec![
        ("server-v0.9.0", vec![("psychose-server-linux-x64", b"x".to_vec())]),
        ("client-v0.3.0-beta", vec![]), // wird noch gebaut
        ("client-v0.1.9", vec![("Psychose-Updater_0.1.9_amd64.deb", b"alt".to_vec())]),
        ("client-v0.2.0-alpha", vec![("Psychose-Updater_0.2.0_amd64.deb", b"deb".to_vec()), ("Psychose-Updater_0.2.0_amd64.AppImage", b"image".to_vec()), ("Psychose-Updater_0.2.0_x64-setup.exe", b"exe".to_vec()), ("SHA256SUMS", b"".to_vec())]),
    ]);
    a.call("source", einladung(&w)).unwrap();
    for (p, inhalt, allein) in [("linux", "image", true), ("windows", "exe", true), ("deb", "deb", false)] {
        a.package = Some(p.into());
        a.refresh();
        let s = a.call("state", json!({})).unwrap()["app_update"].clone();
        assert_eq!((s["version"].as_str(), s["ask"].as_bool()), (Some("0.2.0"), Some(!allein)), "{p}");
        assert_eq!(a.app_waiting(), allein, "{p}");
        assert_eq!(text(Path::new(s["file"].as_str().unwrap())), inhalt);
    }
    a.version = "0.2.0".into();
    a.refresh();
    assert!(a.call("state", json!({})).unwrap()["app_update"].is_null());
}

#[cfg(target_os = "linux")]
#[test]
fn server_programm_erneuert_sich() {
    let t = TempDir::new().unwrap();
    let exe = t.path().join("psychose");
    let start = |list: &str, extra: &[&str]| {
        fs::remove_file(&exe).ok();
        fs::copy(env!("CARGO_BIN_EXE_psychose"), &exe).unwrap();
        let mut c = std::process::Command::new(&exe);
        c.args(["update", "--side", "server", "--dir", "server"]).args(extra).current_dir(t.path()).env("HOME", t.path()).env("PSYCHOSE_PROJEKT", list);
        let o = c.output().unwrap();
        format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))
    };
    let neu = b"#!/bin/sh\n[ \"$1\" = --version ] && echo psychose 9.0.0 || echo \"neu mit $*\"\n".to_vec();
    let gut = projekt(vec![("server-v9.0.0-alpha", vec![("psychose-server-linux-x64", neu)])]);
    let o = start(&gut, &["--repair"]);
    assert!(o.contains("auf Version 9.0.0") && o.contains("neu mit update --side server --dir server --repair"), "{o}");
    assert!(text(&exe).starts_with("#!/bin/sh"));
    assert!(!start(&gut, &["--no-self-update"]).contains("9.0.0"));
    // Startet die neue Version nicht, bleibt die alte
    let kaputt = projekt(vec![("server-v9.0.0", vec![("psychose-server-linux-x64", b"#!/bin/sh\nexit 3\n".to_vec())])]);
    let o = start(&kaputt, &[]);
    assert!(o.contains("startet hier nicht") && o.contains("Einladung fehlt"), "{o}");
    assert_eq!(fs::read(&exe).unwrap(), fs::read(env!("CARGO_BIN_EXE_psychose")).unwrap());
    assert_eq!(fs::read_dir(t.path()).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().contains(".tmp")).count(), 0);
}

/// Mod, die der Modrinth-Nachbau kennt, als Eintrag im Modpack
fn mr_mod(w: &World, file: &str, project: &str, content: &str, server: &str) -> Value {
    let hash = digest("sha512", content.as_bytes()).unwrap();
    w.jars.lock().unwrap().insert(hash.clone(), (project.into(), content.into()));
    json!({"path": format!("mods/{file}"), "hashes": {"sha512": hash}, "env": {"client": "required", "server": server}, "downloads": [format!("{}/cdn/{hash}", w.modrinth)]})
}

fn pack_file(w: &World, name: &str, version: &str, mods: Vec<Value>, over: &[(&str, &[u8])]) -> PathBuf {
    let p = w.tmp.path().join(name);
    fs::write(&p, mrpack_version(version, json!(mods), "neoforge", over)).unwrap();
    p
}

fn plan_file(w: &World, t: &Target, file: &Path, version: &str, notes: &str) -> anyhow::Result<Plan> {
    let d = PackDraft { file, admins: &[], reports: "", public: &w.at, version, notes, modrinth: &w.modrinth, time: psychose::history::now(), progress: &|_| {} };
    plan_pack(&d, t, &w.key)
}

fn upload_plan(w: &World, t: &Target, p: &Plan) -> anyhow::Result<()> {
    t.upload(&p.files, ("latest.json", &sign::seal(&p.latest, &w.key).unwrap()), "Pack", &|_| {})
}

fn publish_file(w: &World, file: &Path, notes: &str) -> Plan {
    let t = w.target();
    let version = psychose::releases::version_id(file).unwrap();
    let p = plan_file(w, &t, file, &version, notes).unwrap();
    upload_plan(w, &t, &p).unwrap();
    p
}

fn texts(c: &[Change]) -> Vec<String> {
    c.iter().map(|c| c.to_string()).collect()
}

/// Webserver, der nur Dateien ausliefert, wie nginx oder ein Webspace
fn statisch(dir: PathBuf) -> String {
    http(move |m, url, _, _| {
        if *m != Method::Get && *m != Method::Head {
            return (405, b"<html>Method Not Allowed</html>".to_vec());
        }
        let path = url.split('?').next().unwrap().trim_start_matches('/');
        match psychose::location::decode(path).ok().and_then(|p| fs::read(dir.join(p)).ok()) {
            Some(b) => (200, b),
            None => (404, b"<html>Not Found</html>".to_vec()),
        }
    })
}

/// Eine .mrpack-Datei auf dem eigenen Server: veröffentlichen, holen, neue Version, Fehlerfälle.
fn mrpack_ablauf(kind: &str) {
    let w = World::new(kind);
    let own = w.mod_jar("eigene.jar", "", "eigene", "1");
    let sodium = mr_mod(&w, "sodium-1.jar", "Sodium", "sodium 1", "unsupported");
    let over: &[(&str, &[u8])] = &[("overrides/mods/eigene.jar", &own), ("overrides/config/a.toml", b"a = 1"), ("overrides/config/g.toml", b"token = \"abcdefgh12345\""), ("overrides/options.txt", b"weg")];
    let v1 = pack_file(&w, "Mein Pack ü.mrpack", "1.0", vec![sodium, mr_mod(&w, "create-1.jar", "Create", "create 1", "required")], over);
    let p = publish_file(&w, &v1, "Los");
    assert_eq!((p.latest.format, p.latest.previous, p.latest.version.as_str(), p.previous.as_deref()), (2, Some(0), "1.0", None));
    assert!(p.latest.sequence >= psychose::history::now() - 60, "Nummer nach der Uhr");
    assert!(p.latest.path.starts_with("packs/") && p.latest.path.ends_with("/Mein-Pack--.mrpack"), "{}", p.latest.path);
    assert!(p.warnings.iter().any(|w| w.contains("g.toml")) && p.warnings.iter().any(|w| w.contains("eigene") && w.contains("Modrinth")), "{:?}", p.warnings);
    assert!(texts(&p.changes).iter().any(|c| c.contains("Create")), "{:?}", p.changes);

    let r = w.update().unwrap();
    assert_eq!(r.version, "1.0");
    assert_eq!(text(&w.dir("mods/create-1.jar")), "create 1");
    assert!(w.dir("mods/sodium-1.jar").is_file() && !w.dir("options.txt").exists());
    let srv = w.tmp.path().join("mcserver");
    fs::create_dir(&srv).unwrap();
    let server = Updater { dir: srv.clone(), side: Side::Server, ..w.updater() };
    server.update(&w.at, &BTreeMap::new(), false, &|_| {}).unwrap();
    assert!(srv.join("mods/create-1.jar").is_file() && !srv.join("mods/sodium-1.jar").exists());

    // Unverändert, gleiche Versionsnummer und leere Nummer werden abgelehnt
    let t = w.target();
    let e = plan_file(&w, &t, &v1, "1.1", "").err().unwrap();
    assert!(matches!(e.downcast_ref::<Stop>(), Some(Stop::Unchanged)), "{e:#}");
    let v2 = pack_file(&w, "v2.mrpack", "1.1", vec![mr_mod(&w, "create-2.jar", "Create", "create 2", "required")], &[("overrides/config/a.toml", b"a = 2")]);
    for bad in ["1.0", " "] {
        assert!(plan_file(&w, &t, &v2, bad, "").err().unwrap().to_string().contains("gibt es schon"), "{bad}");
    }

    let p2 = publish_file(&w, &v2, "Neu");
    assert_eq!(p2.latest.previous, Some(p.latest.sequence));
    assert!(p2.latest.sequence > p.latest.sequence);
    assert!(texts(&p2.changes).contains(&"Aktualisiert Create 1 auf 2".into()), "{:?}", p2.changes);
    assert_eq!(w.update().unwrap().version, "1.1");
    assert!(!w.dir("mods/create-1.jar").exists() && text(&w.dir("mods/create-2.jar")) == "create 2");
    assert_eq!(server.update(&w.at, &BTreeMap::new(), false, &|_| {}).unwrap().version, "1.1");
    // Die Änderungen kommen vom Admin mit, auch wer die alte Version nie hatte, sieht sie
    let latest = w.at.latest(&w.updater().keys).unwrap();
    let log = w.at.release(&latest, &w.tmp.path().join("frisch")).unwrap().meta.changelog;
    assert_eq!(log.iter().map(|e| (e.version.as_str(), e.notes.as_str())).collect::<Vec<_>>(), [("1.1", "Neu"), ("1.0", "Los")]);
    assert_eq!(texts(&log[0].changes), texts(&p2.changes));

    // Fremder Schlüssel
    let fremd = Updater { keys: vec![sign::public(&SigningKey::from_bytes(&[8; 32]))], cache: w.tmp.path().join("fremd"), ..w.updater() };
    assert!(format!("{:#}", fremd.update(&w.at, &BTreeMap::new(), true, &|_| {}).unwrap_err()).contains("unterschrieben"));

    // Zugangsdaten werden nicht veröffentlicht, auch nicht in Dateien, die kein Spieler bekommt
    let token = format!("x = \"ghp_{}\"", "a1".repeat(18));
    for place in ["overrides/config/x.toml", "server-overrides/config/x.toml", "overrides/options.txt"] {
        let bad = pack_file(&w, "boese.mrpack", "2.0", vec![mr_mod(&w, "create-2.jar", "Create", "create 2", "required")], &[(place, token.as_bytes())]);
        let e = plan_file(&w, &w.target(), &bad, "2.0", "").err().unwrap().to_string();
        assert!(e.contains("GitHub-Token"), "{place}: {e}");
    }
    // Auch nicht in großen, in binären und in ganz anderen Dateien
    let gross = format!("{}\n{token}", "zeile\n".repeat(1 << 20));
    let binaer = [&[0xff, 0xfe, 0][..], token.as_bytes()].concat();
    for (place, data) in [("overrides/logs/debug.log", gross.as_bytes()), ("overrides/config/x.dat", &binaer), ("notiz.txt", token.as_bytes())] {
        let bad = pack_file(&w, "boese.mrpack", "2.0", vec![mr_mod(&w, "create-2.jar", "Create", "create 2", "required")], &[(place, data)]);
        assert!(plan_file(&w, &w.target(), &bad, "2.0", "").err().unwrap().to_string().contains("GitHub-Token"), "{place}");
    }
    // Ein Server für Berichte, der nicht im Modpack steht, bekäme nichts
    let gut = pack_file(&w, "gut.mrpack", "2.0", vec![mr_mod(&w, "create-2.jar", "Create", "create 2", "required")], &[]);
    let d = PackDraft { file: &gut, admins: &[], reports: "https://berichte.example.de", public: &w.at, version: "2.0", notes: "", modrinth: &w.modrinth, time: 1, progress: &|_| {} };
    assert!(plan_pack(&d, &w.target(), &w.key).unwrap().warnings.iter().any(|x| x.contains("berichte.example.de")));
    // Was die Spieler nicht lesen könnten, geht gar nicht erst hoch
    let bad = pack_file(&w, "boese.mrpack", "2.0", vec![mr_mod(&w, "create-2.jar", "Create", "create 2", "required")], &[("overrides/config/x.exe", b"x")]);
    assert!(plan_file(&w, &w.target(), &bad, "2.0", "").err().unwrap().to_string().contains("Programm"));
    assert_eq!(w.at.latest(&w.updater().keys).unwrap().version, "1.1");

    // Bei release: lädt der Admin selbst hoch
    let release: Location = "release:o/r".parse().unwrap();
    let d = PackDraft { file: &v2, admins: &[], reports: "", public: &release, version: "3", notes: "", modrinth: &w.modrinth, time: 1, progress: &|_| {} };
    assert!(plan_pack(&d, &w.target(), &w.key).err().unwrap().to_string().contains("Release auf GitHub"));

    // Veränderte Datei auf dem Server fällt auf
    let file = w.root().join(&latest.path);
    let mut b = fs::read(&file).unwrap();
    b[40] ^= 1;
    fs::write(&file, b).unwrap();
    let neu = Updater { dir: w.dir("neu"), cache: w.tmp.path().join("neu-cache"), ..w.updater() };
    fs::create_dir_all(w.dir("neu")).unwrap();
    assert!(format!("{:#}", neu.update(&w.at, &BTreeMap::new(), false, &|_| {}).unwrap_err()).contains("Prüfsumme"));

    // Zurück zum Weg über die Instanz: baut auf der .mrpack-Datei auf
    let p3 = w.publish("3");
    assert_eq!((p3.latest.format, p3.latest.previous), (1, Some(p2.latest.sequence)));
    assert_eq!(w.update().unwrap().version, "3");
}

#[test]
fn mrpack_auf_eigenem_server() {
    mrpack_ablauf("server");
}

#[test]
fn mrpack_im_ordner() {
    mrpack_ablauf("ordner");
}

#[test]
fn mrpack_zwei_admins() {
    let w = World::new("server");
    let file = |n: &str, c: &str| pack_file(&w, n, n, vec![mr_mod(&w, "create-1.jar", "Create", c, "required")], &[]);
    let (a, b) = (w.target(), w.target());
    let pa = plan_file(&w, &a, &file("a", "create a"), "a", "").unwrap();
    let pb = plan_file(&w, &b, &file("b", "create b"), "b", "").unwrap();
    // latest.json ohne die passende Datei nimmt der Server nicht an
    assert!(a.upload(&[], ("latest.json", &sign::seal(&pa.latest, &w.key).unwrap()), "a", &|_| {}).unwrap_err().to_string().contains("fehlt"));
    upload_plan(&w, &a, &pa).unwrap();
    let e = upload_plan(&w, &b, &pb).unwrap_err();
    assert!(e.to_string().contains("jemand anderes"), "{e:#}");
    assert_eq!(w.update().unwrap().version, "a");
}

#[test]
fn statischer_webserver_genuegt() {
    let mut w = World::new("ordner");
    let base = statisch(w.folder.clone().unwrap());
    w.at = Location::Web { base: base.clone(), modrinth: w.modrinth.clone() };
    let v1 = pack_file(&w, "v1.mrpack", "1", vec![mr_mod(&w, "create-1.jar", "Create", "create 1", "required")], &[("overrides/config/a.toml", b"a = 1")]);
    publish_file(&w, &v1, "");
    assert_eq!(w.update().unwrap().version, "1");
    let v2 = pack_file(&w, "v2.mrpack", "2", vec![mr_mod(&w, "create-2.jar", "Create", "create 2", "required")], &[]);
    let p = publish_file(&w, &v2, "");
    assert!(texts(&p.changes).contains(&"Aktualisiert Create 1 auf 2".into()), "{:?}", p.changes);
    assert_eq!(w.update().unwrap().version, "2");
    // Der Weg über die Instanz genauso
    w.publish("3");
    assert_eq!(w.update().unwrap().version, "3");
    // Berichte nimmt so ein Server nicht an, auch wenn er mit seiner Startseite antwortet
    assert!(!psychose::report::send(&base, "x").unwrap());
    let seite = http(|_, _, _, _| (200, b"<!doctype html>".to_vec()));
    assert!(!psychose::report::send(&seite, "x").unwrap());

    // Die App sagt dem Admin, woran es liegt
    let d = w.dirs();
    let (a, _) = app(&w, &d);
    a.call("admin_create", json!({"code": "lang genug"})).unwrap();
    let test = |v: Value| {
        a.call("admin_config", v).unwrap();
        a.call("admin_test", json!({})).unwrap()
    };
    let t = a.call("admin_test", json!({})).unwrap();
    assert_eq!(t["ok"], false, "{t}");
    // Fremde Unterschrift, der Admin hat einen anderen Schlüssel
    let t = test(json!({"to": base}));
    assert!(t["ok"] == false && t["text"].as_str().unwrap().contains("nicht passt"), "{t}");
    fs::remove_file(w.root().join("latest.json")).unwrap();
    let t = test(json!({}));
    assert!(t["ok"] == true && t["text"].as_str().unwrap().contains("noch nichts"), "{t}");
    let t = test(json!({"token": TOKEN}));
    assert!(t["ok"] == false && t["text"].as_str().unwrap().contains("keine Uploads"), "{t}");
    let t = test(json!({"folder": w.root()}));
    assert_eq!(t["ok"], true, "{t}");
    let t = test(json!({"folder": w.tmp.path().join("gibt-es-nicht")}));
    assert!(t["ok"] == false && t["text"].as_str().unwrap().contains("Ordner"), "{t}");
    let t = test(json!({"to": seite, "folder": ""}));
    assert!(t["ok"] == false && t["text"].as_str().unwrap().contains("Webseite"), "{t}");
    let t = test(json!({"to": "http://127.0.0.1:9"}));
    assert!(t["ok"] == false && t["text"].as_str().unwrap().contains("nicht erreichbar"), "{t}");
}

#[test]
fn wechsel_zwischen_github_und_eigenem_server() {
    let w = World::new("server");
    let list = Arc::new(Mutex::new((Value::Null, Vec::<u8>::new())));
    let l = list.clone();
    let base = http(move |_, url, _, _| {
        let l = l.lock().unwrap();
        if url == "/releases" { (200, json!([l.0]).to_string().into_bytes()) } else { (200, l.1.clone()) }
    });
    let release = |tag: &str, date: &str, content: &str| {
        let b = mrpack(json!([mr_mod(&w, "create-1.jar", "Create", content, "required")]), "neoforge", &[]);
        *list.lock().unwrap() = (json!({"tag_name": tag, "published_at": date, "assets": [{"name": "p.mrpack", "browser_download_url": format!("{base}/d/{tag}"), "digest": format!("sha256:{}", psychose::util::sha256(&b))}]}), b);
    };
    let Location::Releases { list: url, home, .. } = format!("release:{base}").parse().unwrap() else { panic!() };
    let github = Location::Releases { list: url, home, modrinth: w.modrinth.clone() };
    let go = |from: &Location| w.updater().update(from, &BTreeMap::new(), false, &|_| {}).unwrap().version;

    release("g1", "2026-01-01T10:00:00Z", "create 1");
    assert_eq!(go(&github), "g1");
    let v = pack_file(&w, "e.mrpack", "e1", vec![mr_mod(&w, "create-1.jar", "Create", "create 2", "required")], &[]);
    publish_file(&w, &v, "");
    assert_eq!(go(&w.at), "e1");
    assert_eq!(text(&w.dir("mods/create-1.jar")), "create 2");
    release("g2", "2099-01-01T10:00:00Z", "create 3");
    assert_eq!(go(&github), "g2");
    assert_eq!(text(&w.dir("mods/create-1.jar")), "create 3");
}

fn pakete(w: &World, v: &str, inhalt: &str) -> Vec<PathBuf> {
    [("amd64.AppImage", "\x7fELF"), ("x64-setup.exe", "MZ"), ("amd64.deb", "!<arch>")].iter().map(|(end, magic)| {
        let p = w.tmp.path().join(format!("Psychose Updater_{v}_{end}"));
        fs::write(&p, format!("{magic}{inhalt}")).unwrap();
        p
    }).collect()
}

fn verteile_app(w: &World, v: &str, inhalt: &str) {
    let (r, files) = psychose::appupdate::prepare(&pakete(w, v, inhalt), None, 1).unwrap();
    w.target().upload(&files, ("app.json", &sign::seal(&r, &w.key).unwrap()), "App", &|_| {}).unwrap();
}

/// Das Server-Programm als kleines Skript, damit sein Start geprüft werden kann
fn skript(v: &str) -> Vec<u8> {
    format!("#!/bin/sh\n[ \"$1\" = --version ] && echo psychose {v} || echo \"neu {v}\"\n").into_bytes()
}

#[test]
fn app_vom_eigenen_server() {
    use psychose::appupdate::*;
    let w = World::new("server");
    w.publish("1");
    let keys = w.updater().keys;
    verteile_app(&w, "0.2.0", "eigen");
    let weg = "http://127.0.0.1:9/releases";

    // GitHub nicht erreichbar, der eigene Server reicht
    let (mut a, _) = app(&w, &w.dirs());
    a.version = "0.1.0".into();
    a.project = weg.into();
    a.call("source", einladung(&w)).unwrap();
    for (system, inhalt) in [("deb", "!<arch>eigen"), ("linux", "\x7fELFeigen")] {
        a.package = Some(system.into());
        a.refresh();
        let s = a.call("state", json!({})).unwrap()["app_update"].clone();
        assert_eq!(s["version"], "0.2.0", "{system}");
        assert_eq!(text(Path::new(s["file"].as_str().unwrap())), inhalt);
    }

    // Gleich neu: der eigene Server. Neuer gewinnt, egal woher.
    let gleich = projekt(vec![("client-v0.2.0", vec![("Psychose-Updater_0.2.0_amd64.AppImage", b"github".to_vec())])]);
    let pick = |list: &str| newest(list, &w.at, &keys, "linux").unwrap().unwrap();
    assert!(!pick(&gleich).files["linux"].path.contains("://"));
    let neuer = projekt(vec![("client-v0.3.0", vec![("Psychose-Updater_0.3.0_amd64.AppImage", b"github".to_vec())])]);
    assert_eq!(pick(&neuer).app, "0.3.0");
    // Fehlt dort die Datei für dieses System, zählt der andere
    assert_eq!(newest(&neuer, &w.at, &keys, "deb").unwrap().unwrap().app, "0.2.0");

    // Die Dateien lassen sich nicht vertauschen, weder beim Hochladen noch danach
    let app_json = fs::read(w.root().join("app.json")).unwrap();
    assert!(w.target().upload(&[], ("server-app.json", &app_json), "x", &|_| {}).is_err());
    fs::write(w.root().join("server-app.json"), &app_json).unwrap();
    assert!(latest_index(SERVER_INDEX, &w.at, &keys).unwrap_err().to_string().contains("unerlaubte Datei"));
    fs::remove_file(w.root().join("server-app.json")).unwrap();
}

/// Server-Programm und App aus den Releases kopieren, danach reicht der eigene Server.
#[test]
fn kopieren_und_server_programm_vom_eigenen_server() {
    use psychose::appupdate::*;
    let w = World::new("server");
    w.publish("1");
    let keys = w.updater().keys;
    let list = projekt(vec![
        ("client-v0.2.0-alpha", vec![("Psychose.Updater_0.2.0_amd64.deb", b"deb".to_vec()), ("Psychose.Updater_0.2.0_amd64.AppImage", b"image".to_vec()), ("Psychose.Updater_0.2.0_x64-setup.exe", b"exe".to_vec())]),
        ("server-v9.0.0", vec![("psychose-server-linux-x64", skript("9.0.0")), ("psychose-server-windows-x64.exe", b"MZ".to_vec())]),
    ]);
    let copy = |t: &Target| mirror(&list, t, &[], &w.key, 1, &|_| {}).unwrap();
    assert_eq!(copy(&w.target()), (Some("0.2.0".into()), Some("9.0.0".into())));
    assert_eq!(copy(&w.target()), (None, None));
    // GitHub lädt noch hoch: nichts Halbes kopieren
    let halb = projekt(vec![("client-v0.3.0", vec![("Psychose.Updater_0.3.0_amd64.deb", b"deb".to_vec())])]);
    assert!(mirror(&halb, &w.target(), &[], &w.key, 1, &|_| {}).unwrap_err().to_string().contains("nicht vollständig"));
    let server = latest_index(SERVER_INDEX, &w.at, &keys).unwrap().unwrap();
    assert_eq!(server.files.keys().collect::<Vec<_>>(), ["server-linux", "server-windows"]);
    let app = latest(&w.at, &keys).unwrap().unwrap();
    assert_eq!(app.files.keys().collect::<Vec<_>>(), ["deb", "linux", "windows"]);
    assert_eq!(psychose::http::get(&w.at.url(&app.files["deb"].path), 100).unwrap(), b"deb");
    // Auch in einen Ordner
    let ordner = w.tmp.path().join("ordner");
    assert_eq!(copy(&Target::Folder(ordner.clone())), (Some("0.2.0".into()), Some("9.0.0".into())));
    assert!(ordner.join("app.json").is_file() && ordner.join("server-app.json").is_file());
    assert_eq!(copy(&Target::Folder(ordner)), (None, None));

    // Bei GitHub baut der zweite Commit auf dem ersten auf
    let g = World::new("github");
    g.publish("1");
    assert_eq!(copy(&g.target()), (Some("0.2.0".into()), Some("9.0.0".into())));
    assert_eq!(copy(&g.target()), (None, None));

    if cfg!(target_os = "linux") {
        let exe = w.tmp.path().join("psychose-bin");
        fs::write(&exe, "alt").unwrap();
        let weg = "http://127.0.0.1:9/releases";
        assert!(self::server_update(weg, &exe, "9.0.0", &w).unwrap().is_none());
        assert_eq!(self::server_update(weg, &exe, "0.1.0", &w).unwrap().as_deref(), Some("9.0.0"));
        assert_eq!(fs::read(&exe).unwrap(), skript("9.0.0"));
        // Das Programm selbst findet den eigenen Server über die Einladung
        fs::remove_file(&exe).unwrap();
        fs::copy(env!("CARGO_BIN_EXE_psychose"), &exe).unwrap();
        let invite = format!("{}#{}", w.quelle().from, w.quelle().keys[0]);
        let o = std::process::Command::new(&exe).args(["update", "--side", "server", "--dir", "server", "--einladung", &invite])
            .current_dir(w.tmp.path()).env("HOME", w.tmp.path()).env("PSYCHOSE_PROJEKT", projekt(vec![])).output().unwrap();
        let o = format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
        assert!(o.contains("auf Version 9.0.0") && o.contains("neu 9.0.0"), "{o}");
    }
}

fn server_update(list: &str, exe: &Path, have: &str, w: &World) -> anyhow::Result<Option<String>> {
    psychose::appupdate::server(list, exe, have, Some((&w.at, &w.updater().keys)))
}

#[test]
fn app_admin_mit_mrpack() {
    let w = World::new("server");
    let d = w.dirs();
    let (mut a, _) = app(&w, &d);
    a.project = projekt(vec![
        ("client-v0.2.0", vec![("Psychose-Updater_0.2.0_amd64.AppImage", b"image".to_vec()), ("Psychose-Updater_0.2.0_amd64.deb", b"deb".to_vec()), ("Psychose-Updater_0.2.0_x64-setup.exe", b"exe".to_vec())]),
        ("server-v0.3.0", vec![("psychose-server-linux-x64", b"x".to_vec()), ("psychose-server-windows-x64.exe", b"MZ".to_vec())]),
    ]);
    let go = |n: &str, v: Value| a.call(&format!("admin_{n}"), v);
    go("create", json!({"code": "lang genug"})).unwrap();
    let public = go("status", json!({})).unwrap()["public"].as_str().unwrap().to_string();
    // Ein eigener Server, der den Schlüssel aus der App kennt
    let dir = w.tmp.path().join("eigener");
    let host = Host::bind("127.0.0.1:0", dir.clone(), TOKEN.into(), vec![public.clone()]).unwrap();
    let base = format!("http://{}", host.addr().unwrap());
    std::thread::spawn(move || host.run());
    go("config", json!({"to": base, "token": "falsch"})).unwrap();
    let t = go("test", json!({})).unwrap();
    assert!(t["ok"] == false && t["text"].as_str().unwrap().contains("Zugang"), "{t}");
    go("config", json!({"token": TOKEN})).unwrap();
    assert_eq!(go("test", json!({})).unwrap()["ok"], true);
    assert!(go("app", json!({})).unwrap().is_null());

    // Ohne Instanz und NeoForge-Version
    let v1 = pack_file(&w, "p.mrpack", "4.0", vec![mr_mod(&w, "create-1.jar", "Create", "create 1", "required")], &[]);
    assert!(go("publish", json!({"version": "4.0", "notes": "", "file": v1})).unwrap_err().to_string().contains("prüfen"));
    let c = go("pack", json!({"file": v1})).unwrap();
    assert!(c["next"] == "4.0" && c["previous"].is_null() && c["files"] == 1 && c["bytes"].as_u64().unwrap() > 0 && c["changes"].is_array(), "{c}");
    pack_file(&w, "p.mrpack", "4.0", vec![mr_mod(&w, "create-1.jar", "Create", "create 1b", "required")], &[]);
    assert!(go("publish", json!({"version": "4.0", "notes": "", "file": v1})).unwrap_err().to_string().contains("geändert"));
    assert!(!dir.join("latest.json").exists());
    go("pack", json!({"file": v1})).unwrap();
    go("publish", json!({"version": "4.0", "notes": "Los", "file": v1})).unwrap();
    assert_eq!(go("pack", json!({"file": v1})).unwrap()["unchanged"], true);
    let t = go("test", json!({})).unwrap();
    assert!(t["ok"] == true && t["text"].as_str().unwrap().contains("Version 4.0 ist erreichbar"), "{t}");
    assert!(a.call("history", json!({})).unwrap().as_array().unwrap().iter().any(|e| e["title"] == "Version 4.0 veröffentlicht"));
    assert_eq!(a.call("state", json!({})).unwrap()["source"], base);
    // Versionsnummer schon vergeben: die nächste wird vorgeschlagen
    let v2 = pack_file(&w, "p2.mrpack", "4.0", vec![mr_mod(&w, "create-2.jar", "Create", "create 2", "required")], &[]);
    let c = go("pack", json!({"file": v2})).unwrap();
    assert!(c["next"] == "4.1" && c["previous"] == "4.0", "{c}");
    // Inzwischen veröffentlicht ein anderer Admin: nicht blind überschreiben
    let neu = pack_file(&w, "p3.mrpack", "4.0.1", vec![mr_mod(&w, "create-3.jar", "Create", "create 3", "required")], &[]);
    let vorher = fs::read(dir.join("latest.json")).unwrap();
    go("pack", json!({"file": neu})).unwrap();
    go("publish", json!({"version": "4.0.1", "notes": "", "file": neu})).unwrap();
    go("pack", json!({"file": v2})).unwrap();
    let nachher = fs::read(dir.join("latest.json")).unwrap();
    fs::write(dir.join("latest.json"), vorher).unwrap();
    assert!(go("publish", json!({"version": "4.1", "notes": "", "file": v2})).unwrap_err().to_string().contains("noch einmal"));
    fs::write(dir.join("latest.json"), nachher).unwrap();

    assert_eq!(go("mirror", json!({})).unwrap(), json!({"app": "0.2.0", "server": "0.3.0"}));
    assert_eq!(go("mirror", json!({})).unwrap(), json!({"app": null, "server": null}));
    let s = go("app", json!({})).unwrap();
    assert!(s["version"] == "0.2.0" && s["server"] == "0.3.0", "{s}");
    assert!(s["links"]["linux"].as_str().unwrap().starts_with(&base) && s["server_links"]["linux"].as_str().unwrap().ends_with("psychose-server-linux-x64"), "{s}");
}

#[test]
fn einrichten_mit_einladung_auf_der_kommandozeile() {
    let w = World::new("server");
    w.publish("1");
    let home = w.tmp.path().join("cli-heim");
    fs::create_dir_all(home.join("spiel")).unwrap();
    let invite = format!("{}#{}", w.quelle().from, w.quelle().keys[0]);
    let run = |args: &[&str]| {
        let o = std::process::Command::new(env!("CARGO_BIN_EXE_psychose")).args(args).current_dir(&home).env("HOME", &home).env("XDG_DATA_HOME", home.join("daten")).output().unwrap();
        (o.status.success(), format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)))
    };
    let (ok, o) = run(&["setup", "--einladung", &invite, "--dir", "spiel"]);
    assert!(ok, "{o}");
    assert_eq!(text(&home.join("spiel/mods/create-1.jar")), "create 1");
    assert_eq!(Quelle::read(&home.join("spiel")).unwrap().from, w.quelle().from);
    // Genau eins von --source und --mrpack
    for args in [&["publish", "--to", "https://x.de", "--version", "1"][..], &["publish", "--to", "https://x.de", "--source", "a", "--mrpack", "b", "--version", "1"]] {
        let (ok, o) = run(args);
        assert!(!ok && o.contains("--mrpack"), "{o}");
    }
}
