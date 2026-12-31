//! Fehlerbericht für den Admin: ein lesbarer Text ohne Zugangsdaten und Benutzernamen.
use crate::{history, http, launchers::{Dirs, Install}, pruefen::{self, NAME, NOTE, plain}, problem::{Problem, excerpt}, setup::updater};
use anyhow::{Result, bail};
use std::{fmt::Write, fs, path::Path};

/// Mehr nimmt der Server nicht an
pub const MAX: usize = 512 << 10;

/// Entfernt, was niemanden etwas angeht: Zugangsdaten, Benutzername, IP- und Mail-Adressen.
pub fn clean(text: &str, home: &Path, user: &str) -> String {
    let mut t = text.to_string();
    let h = home.to_string_lossy();
    if h.len() > 3 {
        for form in [h.to_string(), h.replace('\\', "/"), h.replace('\\', "\\\\"), h.replace(' ', "%20")] {
            t = t.replace(&form, "~");
        }
    }
    if user.len() > 2 {
        t = t.replace(user, "<benutzer>");
    }
    t.split_inclusive('\n').map(clean_line).collect()
}

fn clean_line(l: &str) -> String {
    let low = l.to_ascii_lowercase();
    // Ganze Zeile weg, wenn darin ein Zugang stehen könnte
    if ["accesstoken", "access_token", "authorization", "bearer ", "session id is", "clienttoken", "refresh_token", "password", "passwort", "api_key", "apikey", "webhook"].iter().any(|w| low.contains(w)) {
        return "[Zeile mit möglichen Zugangsdaten entfernt]\n".into();
    }
    let mut out = String::with_capacity(l.len());
    for part in l.split_inclusive(|c: char| !(c.is_alphanumeric() || ".:@_-+".contains(c))) {
        let end = part.trim_end_matches(|c: char| !(c.is_alphanumeric() || ".:@_-+".contains(c))).len();
        let (word, rest) = part.split_at(end);
        let bare = word.trim_matches(['.', ':']);
        let host = bare.rsplit_once(':').map_or(bare, |x| x.0);
        let v4 = host.parse::<std::net::Ipv4Addr>().is_ok_and(|a| !a.is_loopback() && !a.is_unspecified());
        let v6 = bare.matches(':').count() > 2 && bare.parse::<std::net::Ipv6Addr>().is_ok_and(|a| !a.is_loopback());
        let mail = bare.split_once('@').is_some_and(|(a, b)| !a.is_empty() && b.contains('.') && b.rsplit('.').next().is_some_and(|e| e.len() > 1 && e.chars().all(|c| c.is_ascii_alphabetic())) && !l.trim_start().starts_with("at "));
        // Sehr lange Zufallsketten sind fast immer Schlüssel (JWT und Ähnliches)
        let key = word.len() > 90 && !word.contains("..");
        out += if v4 || v6 { "<ip>" } else if mail { "<mail>" } else if key { "<entfernt>" } else { word };
        out += rest;
    }
    out
}

/// Der vollständige Bericht, genau so, wie er gesendet wird.
pub fn build(dirs: &Dirs, p: &Problem, name: &str, note: &str) -> String {
    let (name, note) = (&plain(name, NAME, false), &plain(note, NOTE, true));
    let mut t = String::new();
    let mut s = sysinfo::System::new();
    s.refresh_memory();
    let line = |t: &mut String, k: &str, v: &str| if !v.is_empty() { let _ = writeln!(t, "{k}: {v}"); };
    let _ = writeln!(t, "{}\n", p.title);
    line(&mut t, "Von", name.trim());
    line(&mut t, "Nachricht", note.trim());
    line(&mut t, "Ursache", &p.cause);
    line(&mut t, "Meldung", &p.detail);
    line(&mut t, "Launcher", &p.launcher);
    line(&mut t, "Updater", env!("CARGO_PKG_VERSION"));
    line(&mut t, "System", &format!("{}, {} GB Arbeitsspeicher", sysinfo::System::long_os_version().unwrap_or_default(), s.total_memory() >> 30));
    if !p.dir.as_os_str().is_empty() {
        let u = updater(dirs, &p.dir, &[]);
        if let Ok(Some(st)) = u.state() {
            line(&mut t, "Version des Packs", &st.version);
            st.versions.iter().for_each(|(k, v)| line(&mut t, k, v));
        }
        let own: Vec<String> = fs::read_dir(p.dir.join("mods")).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| !u.owns(&format!("mods/{n}")) && format!("mods/{n}") != crate::setup::HELPER_FILE).collect();
        line(&mut t, "Eigene Mods", &if own.is_empty() { "keine".into() } else { own.join(", ") });
    }
    let _ = writeln!(t, "\n=== Verlauf ===");
    for e in history::read(dirs, 12) {
        let _ = writeln!(t, "{} {} {}{}", e.time, e.launcher, e.title, if e.error { format!(": {}", e.lines.join(" ")) } else { String::new() });
    }
    if let Some(l) = &p.log {
        let _ = writeln!(t, "\n=== {} ===\n{}", l.file_name().unwrap_or_default().to_string_lossy(), excerpt(l, 300 << 10));
        let latest = p.dir.join("logs/latest.log");
        if *l != latest && latest.is_file() {
            let _ = writeln!(t, "\n=== latest.log ===\n{}", excerpt(&latest, 120 << 10));
        }
    }
    let user = std::env::var("USERNAME").or_else(|_| std::env::var("USER")).unwrap_or_default();
    let mut t = clean(&t, &dirs.home, &user);
    if t.len() > MAX {
        let mut n = MAX;
        while !t.is_char_boundary(n) {
            n -= 1;
        }
        t.truncate(n);
    }
    t
}

/// Kategorien für Feedback. Der Admin kann in der Liste danach filtern.
pub const TOPICS: [&str; 5] = ["Server", "Modpack", "Updater", "Launcher", "Sonstiges"];

/// Wunsch, Lob oder Problem, das der Spieler selbst schreibt. Nur bei einem Problem gehen technische Angaben mit.
pub fn feedback(dirs: &Dirs, topic: &str, kind: &str, i: Option<&Install>, name: &str, note: &str, log: bool) -> Result<String> {
    pruefen::input(name, NAME, "Dein Name")?;
    pruefen::input(note, NOTE, "Deine Nachricht")?;
    let (name, note) = (&plain(name, NAME, false), &plain(note, NOTE, true));
    if !TOPICS.contains(&topic) {
        bail!("Unbekannte Kategorie");
    }
    let title = match kind {
        "wish" => "Wunsch",
        "praise" => "Lob",
        "problem" => "Problem",
        _ => bail!("Unbekannte Art von Feedback"),
    };
    let first: String = note.trim().lines().next().unwrap_or_default().chars().take(60).collect();
    let title = format!("{topic}, {title}: {first}");
    if kind == "problem" {
        let mut p = Problem { title, ..Default::default() };
        if let Some(i) = i {
            (p.launcher, p.dir) = (i.launcher.name().into(), i.dir.clone());
            p.log = Some(i.dir.join("logs/latest.log")).filter(|l| log && l.is_file());
        }
        return Ok(build(dirs, &p, name, note));
    }
    let from = if name.trim().is_empty() { String::new() } else { format!("Von: {}\n", name.trim()) };
    let user = std::env::var("USERNAME").or_else(|_| std::env::var("USER")).unwrap_or_default();
    Ok(clean(&format!("{title}\n\n{from}Nachricht: {}\n", note.trim()), &dirs.home, &user))
}

/// Schickt den Bericht an den Server des Admins. `false`: Dort nimmt niemand Berichte an.
pub fn send(base: &str, text: &str) -> Result<bool> {
    let (code, body) = http::send(http::Method::Post, &format!("{base}/berichte"), &[("content-type", "text/plain; charset=utf-8")], text.as_bytes())?;
    match code {
        // Ein Webserver, der nur Dateien ausliefert, antwortet manchmal mit seiner Startseite
        200 | 201 => Ok(!body.trim_ascii_start().starts_with(b"<")),
        403 | 404 | 405 | 501 => Ok(false),
        429 => bail!("Der Server hat gerade schon viele Berichte bekommen. Bitte später noch einmal."),
        _ => bail!("Der Server antwortet mit Fehler {code}: {}", http::short(&body)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nichts_privates() {
        let t = "C:\\Users\\Mia Muster\\mods C:/Users/Mia Muster/x Benutzer Mia Muster\n--accessToken abc123 x\n(Session ID is token:1:2)\nServer 84.23.1.9:25565, 127.0.0.1 und 2001:db8::1, mia@mail.de\n\tat TRANSFORMER/create@6.0.10/com.x.Y.z(Y.java:2)\nVersion 1.21.1, 08:25:36\n";
        let c = clean(t, Path::new("C:\\Users\\Mia Muster"), "Mia Muster");
        for w in ["Mia", "mia@", "abc123", "84.23", "token:1", "2001:db8"] {
            assert!(!c.contains(w), "{w}: {c}");
        }
        for w in ["~\\mods", "~/x", "127.0.0.1", "create@6.0.10/com.x.Y.z(Y.java:2)", "Version 1.21.1, 08:25:36", "<ip>, "] {
            assert!(c.contains(w), "{w}: {c}");
        }
    }
}
