//! Ganzer Ablauf vom Veröffentlichen bis zum Zurückrollen, für jeden Speicherort gleich.
use base64::{Engine, prelude::BASE64_STANDARD as B64};
use ed25519_dalek::SigningKey;
use psychose::{location::Location, pack::*, publish::*, serve::Host, sign, update::*, util::*};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::{Path, PathBuf}, sync::{Arc, Mutex}};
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
        let at = if kind == "github" {
            let b = github(git.clone());
            Location::Github { owner: "o".into(), repo: "pack".into(), branch: "main".into(), raw: format!("{b}/raw"), api: format!("{b}/api") }
        } else {
            let h = Host::bind("127.0.0.1:0", dir.clone(), TOKEN.into(), vec![sign::public(&key)]).unwrap();
            let base = format!("http://{}", h.addr().unwrap());
            std::thread::spawn(move || h.run());
            folder = (kind == "ordner").then_some(dir);
            Location::Web { base }
        };
        let jars = Jars::default();
        let w = World { modrinth: modrinth(jars.clone()), tmp, jars, at, folder, key, git };
        for (f, p, c) in [("sodium-1.jar", "Sodium", "sodium 1"), ("create-1.jar", "Create", "create 1"), ("map-1.jar", "Map", "map 1")] {
            w.jar(f, p, c);
        }
        put(&w.src("mods/eigene.jar"), "nur beim admin");
        put(&w.src("mods/social-credit-2.jar"), "selbst gehostet \u{1}");
        fs::write(w.src("mods/social-credit-2.jar"), [0xff, 0xfe, 0, 1]).unwrap();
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
    fn rules(&self) -> Rules {
        toml::from_str(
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
        .unwrap()
    }
    fn target(&self) -> Target {
        let mut t = Target::new(&self.at, self.folder.clone(), Some(TOKEN.into())).unwrap();
        t.connect().unwrap();
        t
    }
    fn plan(&self, t: &Target, version: &str) -> anyhow::Result<Plan> {
        let d = Draft { source: &self.src(""), rules: &self.rules(), public: &self.at, version, notes: "Hallo", modrinth: &self.modrinth, time: 1 };
        plan(&d, t, &self.key)
    }
    fn publish(&self, version: &str) -> Plan {
        let t = self.target();
        let p = self.plan(&t, version).unwrap();
        t.upload(&p.files, &sign::seal(&p.latest, &self.key).unwrap(), version).unwrap();
        p
    }
    fn updater(&self) -> Updater {
        Updater { dir: self.dir(""), cache: self.tmp.path().join("cache"), side: Side::Client, keys: vec![sign::public(&self.key)] }
    }
    fn update(&self) -> anyhow::Result<Report> {
        self.updater().update(&self.at, &BTreeMap::new(), false, &|_, _, _| {})
    }
}

fn ablauf(kind: &str) {
    let w = World::new(kind);
    let p = w.publish("1.0");
    assert_eq!(p.changes.len(), 5, "{:?}", p.changes);
    assert_eq!(p.warnings.len(), 1, "{:?}", p.warnings);
    assert!(w.plan(&w.target(), "1.1").err().unwrap().to_string().contains("nichts geändert"));
    assert!(w.plan(&w.target(), "1.0").err().unwrap().to_string().contains("gibt es schon"));

    // Erste Installation, eigene Dateien des Spielers bleiben
    put(&w.dir("mods/meine.jar"), "meins");
    put(&w.dir("options.txt"), "fov:90");
    let r = w.update().unwrap();
    assert_eq!((r.added.len(), r.version.as_str()), (6, "1.0"), "{r:?}");
    assert_eq!(r.versions["neoforge"], "21.1.200");
    assert_eq!(text(&w.dir("mods/create-1.jar")), "create 1");
    assert_eq!(fs::read(w.dir("mods/social-credit-2.jar")).unwrap(), [0xff, 0xfe, 0, 1]);
    assert_eq!(text(&w.dir("config/a b/größe.toml")), "x = 1");
    for f in ["mods/map-1.jar", "mods/eigene.jar", "config/alt.bak"] {
        assert!(!w.dir(f).exists(), "{f}");
    }
    assert!(w.update().unwrap().current);
    assert!(w.updater().rollback().is_err(), "nach der ersten Installation gibt es kein Zurück");

    // Server bekommt keine Client-Mods
    let srv = w.tmp.path().join("mcserver");
    fs::create_dir(&srv).unwrap();
    Updater { dir: srv.clone(), side: Side::Server, ..w.updater() }.update(&w.at, &BTreeMap::new(), false, &|_, _, _| {}).unwrap();
    assert!(srv.join("mods/create-1.jar").exists() && !srv.join("mods/sodium-1.jar").exists());

    // Optionale Mod einschalten, Auswahl bleibt gemerkt
    let on = BTreeMap::from([("map".to_string(), true)]);
    assert_eq!(w.updater().update(&w.at, &on, false, &|_, _, _| {}).unwrap().added, ["mods/map-1.jar"]);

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
    assert_eq!(r.kept, ["config/a b/größe.toml"]);
    assert_eq!(r.conflicts, ["config/pflicht.toml"]);
    assert_eq!(text(&w.dir("config/a b/größe.toml")), "x = 99");
    assert_eq!(text(&w.dir("config/pflicht.toml")), "p = 2");
    assert!(!w.dir("mods/create-1.jar").exists() && !w.dir("mods/sodium-1.jar").exists() && w.dir("mods/map-1.jar").exists());
    let log = w.at.release(&w.at.latest(&w.updater().keys).unwrap()).unwrap().meta.changelog;
    assert_eq!(log.iter().map(|e| e.version.as_str()).collect::<Vec<_>>(), ["1.1", "1.0"]);

    // Zurückrollen, danach nicht sofort wieder aktualisieren
    assert_eq!(w.updater().rollback().unwrap(), "1.0");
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
    let r = w.updater().update(&w.at, &BTreeMap::new(), true, &|_, _, _| {}).unwrap();
    assert_eq!(r.replaced, ["mods/create-2.jar"]);
    assert_eq!(text(&w.dir("mods/create-2.jar")), "create 2");
    assert_eq!((text(&w.dir("mods/meine.jar")), text(&w.dir("options.txt"))), ("meins".into(), "fov:90".into()));

    // Fremder Schlüssel wird abgelehnt
    let fremd = Updater { keys: vec![sign::public(&SigningKey::from_bytes(&[8; 32]))], ..w.updater() };
    assert!(format!("{:#}", fremd.update(&w.at, &BTreeMap::new(), true, &|_, _, _| {}).unwrap_err()).contains("unterschrieben"));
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
    a.upload(&pa.files, &sign::seal(&pa.latest, &w.key).unwrap(), "1").unwrap();
    let e = b.upload(&pb.files, &sign::seal(&pb.latest, &w.key).unwrap(), "2").unwrap_err();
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
    assert!(t.upload(&p.files, b"{}", "1").unwrap_err().to_string().contains("Zugang"));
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
        let weg = Location::Web { base: w.at.url("versions/fehlt") };
        assert!(w.updater().update(&weg, &BTreeMap::new(), false, &|_, _, _| {}).is_err());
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
        let l = Latest { format: 1, sequence: 1, version: "1".into(), path: "versions/1".into(), pack_sha256: ph, meta_sha256: sha256(&meta) };
        let r = Release::load(&l, |p, _| Ok(match p.rsplit('/').next().unwrap() { "index.toml" => index.clone(), "pack.toml" => pack.clone(), _ => meta.clone() }));
        assert_eq!(r.is_ok(), ok, "{path}");
    }
}
