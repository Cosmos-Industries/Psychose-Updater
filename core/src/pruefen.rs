//! Schutz vor fremden Inhalten: Texte aus dem Netz, Dateien im Modpack und Mod-Dateien.
//! Eine schädliche Mod sicher erkennen kann das nicht. Mods sind Programme, deshalb zählt, woher sie kommen.
use anyhow::{Context, Result, bail};
use std::io::{Read, Seek};

pub const NAME: usize = 40;
pub const NOTE: usize = 2000;

/// Kürzt und entfernt Steuerzeichen und Zeichen, die die Leserichtung umdrehen. Damit lässt sich Text nicht als etwas anderes tarnen.
pub fn plain(text: &str, max: usize, lines: bool) -> String {
    let bad = |c: char| c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{200e}' | '\u{200f}' | '\u{2028}' | '\u{2029}' | '\u{feff}');
    let t = text.replace("\r\n", "\n");
    let one = |c: char| match c {
        '\n' | '\t' if lines => Some(c),
        '\n' | '\t' | '\r' => Some(' '),
        c if bad(c) => None,
        c => Some(c),
    };
    t.chars().filter_map(one).take(max).collect()
}

/// Eingabe des Spielers. Zu lang ist ein Fehler, damit nichts still verloren geht.
pub fn input(text: &str, max: usize, what: &str) -> Result<()> {
    if text.chars().count() > max {
        bail!("{what} ist zu lang, höchstens {max} Zeichen");
    }
    Ok(())
}

const PROGRAMS: [&str; 15] = ["exe", "bat", "cmd", "com", "ps1", "vbs", "vbe", "wsf", "hta", "scr", "msi", "lnk", "pif", "sh", "desktop"];

fn program(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, e)| PROGRAMS.contains(&e.to_ascii_lowercase().as_str()))
}

/// Dateien, die ein Modpack nie mitbringen darf: Programme, Mods an falscher Stelle und die Einstellungen des Servers.
pub fn forbidden(path: &str) -> Option<&'static str> {
    let low = path.to_ascii_lowercase();
    if program(&low) || !low.starts_with("mods/") && [".jar", ".dll", ".so"].iter().any(|e| low.ends_with(e)) {
        return Some("ist ein Programm");
    }
    let own = ["server.properties", "eula.txt", "ops.json", "whitelist.json", "banned-players.json", "banned-ips.json", "user_jvm_args.txt"];
    own.contains(&&*low).then_some("gehört dem Server-Admin")
}

/// Grobe Prüfung einer Mod, die nicht von Modrinth kommt: echte Mod-Datei ohne versteckte Programme.
pub fn jar(r: impl Read + Seek, name: &str) -> Result<()> {
    let z = zip::ZipArchive::new(r).with_context(|| format!("{name} ist keine gültige Mod-Datei"))?;
    if let Some(p) = z.file_names().find(|n| program(n)) {
        bail!("{name} enthält ein Programm ({}). Das ist bei Mods ungewöhnlich und kann schädlich sein, deshalb wurde die Datei nicht übernommen.", plain(p, 80, false));
    }
    Ok(())
}

/// Von hier dürfen Mods eines Modpack-Releases kommen, wie im Modrinth-Format vorgesehen, dazu CurseForge.
pub fn source(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else { return crate::http::check_url(url).is_ok() };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("").to_ascii_lowercase();
    ["cdn.modrinth.com", "github.com", "raw.githubusercontent.com", "gitlab.com", "edge.forgecdn.net", "mediafilez.forgecdn.net", "media.forgecdn.net"].contains(&&*host)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texte_dateien_quellen() {
        assert_eq!(plain("a\u{1b}[31m\u{202e}b\nc", 9, false), "a[31mb c");
        assert_eq!(plain("a\r\nb\tä🐑", 5, true), "a\nb\tä");
        assert!(input(&"ä".repeat(40), 40, "Name").is_ok() && input(&"ä".repeat(41), 40, "Name").is_err());
        for p in ["config/x.exe", "run.sh", "Start.BAT", "config/a.jar", "server.properties", "ops.json"] {
            assert!(forbidden(p).is_some(), "{p}");
        }
        for p in ["mods/a.jar", "config/a.toml", "kubejs/a.js", "config/server.properties.txt"] {
            assert!(forbidden(p).is_none(), "{p}");
        }
        for u in ["https://cdn.modrinth.com/a.jar", "https://github.com/o/r/a.jar", "http://127.0.0.1:1/a"] {
            assert!(source(u), "{u}");
        }
        for u in ["https://evil.de/a", "https://cdn.modrinth.com.evil.de/a", "https://cdn.modrinth.com@evil.de/a", "https://evil.de/cdn.modrinth.com", "http://cdn.modrinth.com/a", "file:///etc/x"] {
            assert!(!source(u), "{u}");
        }
        assert!(jar(std::io::Cursor::new(b"kein zip"), "x.jar").is_err());
    }
}
