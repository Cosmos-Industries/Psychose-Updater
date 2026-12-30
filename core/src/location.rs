use crate::{http, pack::{Latest, Release}, sign, util};
use anyhow::{Context, Result, bail};

/// Wo das Pack liegt. Spieler lesen beide Arten gleich, nur das Veröffentlichen unterscheidet sich.
#[derive(Clone, Debug, PartialEq)]
pub enum Location {
    /// `github:besitzer/repo` oder `github:besitzer/repo@branch`, das Repo muss öffentlich sein
    Github { owner: String, repo: String, branch: String, raw: String, api: String },
    /// `https://pack.example.de/psychose`
    Web { base: String },
}

impl std::str::FromStr for Location {
    type Err = anyhow::Error;
    fn from_str(s: &str) -> Result<Self> {
        let s = s.trim().trim_end_matches('/');
        let gh = s.strip_prefix("github:").or_else(|| s.strip_prefix("https://github.com/"));
        let Some(gh) = gh else {
            http::check_url(s).context("Speicherort muss github:besitzer/repo oder https://… sein")?;
            if s.contains(['?', '#']) {
                bail!("Die Adresse darf kein ? oder # enthalten: {s}");
            }
            return Ok(Location::Web { base: s.into() });
        };
        let (name, branch) = gh.split_once('@').unwrap_or((gh, "main"));
        let (owner, repo) = name.split_once('/').context("GitHub-Repo fehlt: github:besitzer/repo")?;
        let repo = repo.trim_end_matches(".git");
        let ok = |x: &str| !x.is_empty() && !x.starts_with('.') && x.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
        if !ok(owner) || !ok(repo) || !ok(branch) {
            bail!("Ungültiges GitHub-Repo: {s}");
        }
        Ok(Location::Github {
            owner: owner.into(),
            repo: repo.into(),
            branch: branch.into(),
            raw: "https://raw.githubusercontent.com".into(),
            api: "https://api.github.com".into(),
        })
    }
}

impl Location {
    /// Öffentliche Adresse einer Datei am Speicherort
    pub fn url(&self, path: &str) -> String {
        let path = encode(path);
        match self {
            Location::Github { owner, repo, branch, raw, .. } => format!("{raw}/{owner}/{repo}/{branch}/{path}"),
            Location::Web { base } => format!("{base}/{path}"),
        }
    }

    /// Neuester Stand, Unterschrift geprüft. Bei GitHub kann er durch deren Cache einige Minuten alt sein.
    pub fn latest(&self, keys: &[String]) -> Result<Latest> {
        let raw = http::get(&self.url("latest.json"), 1 << 20).context("Neueste Version abrufen")?;
        sign::open(&raw, keys)
    }

    pub fn release(&self, latest: &Latest) -> Result<Release> {
        Release::load(latest, |path, limit| http::get(&self.url(path), limit))
    }
}

pub fn encode(path: &str) -> String {
    path.bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

pub fn decode(s: &str) -> Result<String> {
    let b = s.as_bytes();
    let (mut out, mut i) = (Vec::new(), 0);
    while i < b.len() {
        if b[i] == b'%' {
            let h = s.get(i + 1..i + 3).context("Ungültige Adresse")?;
            out.push(u8::from_str_radix(h, 16)?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    let p = String::from_utf8(out)?;
    util::safe_rel(&p)?;
    Ok(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adressen() {
        let u = |s: &str| s.parse::<Location>().map(|l| l.url("a b.json"));
        assert_eq!(u("github:org/pack").unwrap(), "https://raw.githubusercontent.com/org/pack/main/a%20b.json");
        assert_eq!(u("https://github.com/org/pack@dev").unwrap(), "https://raw.githubusercontent.com/org/pack/dev/a%20b.json");
        assert_eq!(u("https://x.de/p/").unwrap(), "https://x.de/p/a%20b.json");
        for s in ["github:org", "github:org/a/b", "github:../x", "http://x.de", "https://x.de/?a=1", "x"] {
            assert!(u(s).is_err(), "{s}");
        }
        assert_eq!(decode(&encode("config/ä b+c%.toml")).unwrap(), "config/ä b+c%.toml");
        assert!(decode("%2e%2e/x").is_err() && decode("a%zz").is_err() && decode("a%2").is_err());
    }
}
