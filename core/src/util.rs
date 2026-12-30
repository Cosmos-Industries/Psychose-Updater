use anyhow::{Context, Result, bail};
use sha2::Digest;
use std::{fs, io::Read, path::Path};

/// Prüft einen Pfad aus dem Netz. Erlaubt sind nur relative Pfade, die auf Windows und Linux im Ordner bleiben.
pub fn safe_rel(p: &str) -> Result<()> {
    let ok = !p.is_empty()
        && p.len() < 400
        && !p.chars().any(|c| c.is_control() || "\\:*?\"<>|".contains(c))
        && p.split('/').all(|s| {
            let stem = s.split('.').next().unwrap_or("").trim().to_ascii_lowercase();
            let reserved = matches!(stem.as_str(), "con" | "prn" | "aux" | "nul")
                || (stem.len() == 4
                    && (stem.starts_with("com") || stem.starts_with("lpt"))
                    && stem.as_bytes()[3].is_ascii_digit());
            !s.is_empty() && !s.ends_with(['.', ' ']) && !reserved
        });
    if !ok {
        bail!("Unerlaubter Pfad im Pack: {p:?}");
    }
    Ok(())
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub fn sha256(b: &[u8]) -> String {
    hex(&sha2::Sha256::digest(b))
}

/// Prüfsumme in einem der packwiz-Formate. md5 und murmur2 sind nicht fälschungssicher und werden abgelehnt.
pub fn digest(format: &str, mut r: impl Read) -> Result<String> {
    fn run<D: Digest>(r: &mut impl Read) -> Result<String> {
        let (mut d, mut buf) = (D::new(), vec![0; 1 << 16]);
        loop {
            let n = r.read(&mut buf)?;
            if n == 0 {
                return Ok(hex(&d.finalize()));
            }
            d.update(&buf[..n]);
        }
    }
    match format {
        "sha256" => run::<sha2::Sha256>(&mut r),
        "sha512" => run::<sha2::Sha512>(&mut r),
        "sha1" => run::<sha1::Sha1>(&mut r),
        f => bail!("Prüfsummen-Format {f} wird nicht unterstützt (sha256, sha512, sha1)"),
    }
}

pub fn digest_file(format: &str, p: &Path) -> Result<String> {
    digest(format, fs::File::open(p).with_context(|| format!("{} lesen", p.display()))?)
}

/// Schreibt erst daneben und tauscht dann, damit nie eine halbe Datei liegen bleibt.
pub fn write_atomic(p: &Path, data: &[u8]) -> Result<()> {
    use std::io::Write;
    let dir = p.parent().context("Pfad ohne Ordner")?;
    fs::create_dir_all(dir)?;
    let tmp = dir.join(format!(".{}.{}.tmp", std::process::id(), random_hex(6)?));
    let res = (|| {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(data)?;
        f.sync_all()?;
        fs::rename(&tmp, p)
    })();
    if res.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    res.with_context(|| format!("{} schreiben", p.display()))
}

pub fn random_hex(n: usize) -> Result<String> {
    let mut b = vec![0; n];
    getrandom::fill(&mut b).map_err(|e| anyhow::anyhow!("Zufallszahlen: {e}"))?;
    Ok(hex(&b))
}

/// Einfaches Muster: `*` steht für beliebig viele Zeichen, Groß/Klein ist egal.
pub fn matches(pattern: &str, text: &str) -> bool {
    let (p, t) = (pattern.to_lowercase(), text.to_lowercase());
    let parts: Vec<&str> = p.split('*').collect();
    if parts.len() == 1 {
        return p == t;
    }
    let (first, last) = (parts[0], parts[parts.len() - 1]);
    if t.len() < first.len() + last.len() || !t.starts_with(first) || !t.ends_with(last) {
        return false;
    }
    let mut rest = &t[first.len()..t.len() - last.len()];
    parts[1..parts.len() - 1].iter().all(|m| match rest.find(m) {
        Some(i) => {
            rest = &rest[i + m.len()..];
            true
        }
        None => false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pfade() {
        for p in ["mods/a.jar", "config/x y/ä+[1].toml", "a"] {
            assert!(safe_rel(p).is_ok(), "{p}");
        }
        for p in ["", "/etc/x", "../x", "a/../b", "a//b", "a\\b", "C:/x", "mods/con.txt", "x/COM1", "a.", "a/b ", "a\nb", "a/./b"] {
            assert!(safe_rel(p).is_err(), "{p}");
        }
    }

    #[test]
    fn muster() {
        assert!(matches("social-credit-*.jar", "Social-Credit-2.0.jar"));
        assert!(matches("*", "x") && matches("a*b*c", "aXbYc") && matches("Create", "create"));
        assert!(!matches("a*a", "a") && !matches("create", "create deco") && !matches("a*b*c", "aXc"));
    }
}
