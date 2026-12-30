//! Trägt den Server in die Serverliste von Minecraft ein (`servers.dat`, NBT ohne Komprimierung).
//! Alles andere in der Datei bleibt Byte für Byte erhalten.
use crate::util::write_atomic;
use anyhow::{Context, Result};
use std::{fs, path::Path};

/// Liefert `false`, wenn der Server schon in der Liste steht. `old` ist die bisher eingetragene Adresse.
pub fn add(dir: &Path, old: &str, name: &str, address: &str) -> Result<bool> {
    let file = dir.join("servers.dat");
    let data = match fs::read(&file) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => vec![10, 0, 0, 0],
        r => r.context("Serverliste lesen")?,
    };
    let new = edit(&data, old, name, address).context("Die Serverliste hat ein unbekanntes Format")?;
    let changed = new != data;
    if changed {
        write_atomic(&file, &new)?;
    }
    Ok(changed)
}

struct Nbt<'a>(&'a [u8], usize);

impl<'a> Nbt<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let s = self.0.get(self.1..self.1.checked_add(n)?)?;
        self.1 += n;
        Some(s)
    }
    fn byte(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }
    fn len(&mut self) -> Option<usize> {
        usize::try_from(i32::from_be_bytes(self.take(4)?.try_into().ok()?)).ok()
    }
    fn text(&mut self) -> Option<&'a [u8]> {
        let n = u16::from_be_bytes(self.take(2)?.try_into().ok()?);
        self.take(n.into())
    }
    fn skip(&mut self, tag: u8, depth: u32) -> Option<()> {
        if depth > 32 {
            return None;
        }
        match tag {
            1 => drop(self.take(1)?),
            2 => drop(self.take(2)?),
            3 | 5 => drop(self.take(4)?),
            4 | 6 => drop(self.take(8)?),
            8 => drop(self.text()?),
            7 | 11 | 12 => {
                let size = match tag { 7 => 1, 11 => 4, _ => 8 };
                let n = self.len()?;
                self.take(n.checked_mul(size)?)?;
            }
            9 => {
                let (t, n) = (self.byte()?, self.len()?);
                if t == 0 {
                    return (n == 0).then_some(());
                }
                for _ in 0..n {
                    self.skip(t, depth + 1)?;
                }
            }
            10 => while let t @ 1.. = self.byte()? {
                self.text()?;
                self.skip(t, depth + 1)?;
            },
            _ => return None,
        }
        Some(())
    }
}

fn string(s: &str) -> Option<Vec<u8>> {
    Some([&u16::try_from(s.len()).ok()?.to_be_bytes(), s.as_bytes()].concat())
}

/// Name und Adresse des ersten Servers in der Liste
pub fn first(data: &[u8]) -> Option<(String, String)> {
    let mut n = Nbt(data, 0);
    (n.byte()? == 10).then_some(())?;
    n.text()?;
    while let t @ 1.. = n.byte()? {
        if n.text()? != b"servers" || t != 9 {
            n.skip(t, 0)?;
            continue;
        }
        if n.byte()? != 10 || n.len()? == 0 {
            return None;
        }
        let (mut name, mut ip) = (String::new(), String::new());
        while let t @ 1.. = n.byte()? {
            let to = match n.text()? {
                b"name" if t == 8 => &mut name,
                b"ip" if t == 8 => &mut ip,
                _ => {
                    n.skip(t, 0)?;
                    continue;
                }
            };
            *to = String::from_utf8(n.text()?.to_vec()).ok()?;
        }
        return (!ip.is_empty()).then_some((name, ip));
    }
    None
}

fn edit(data: &[u8], old: &str, name: &str, address: &str) -> Option<Vec<u8>> {
    let field = |k: &str, v: &str| Some([vec![8], string(k)?, string(v)?].concat());
    let entry = [field("name", name)?, field("ip", address)?, vec![0]].concat();
    let mut n = Nbt(data, 0);
    if n.byte()? != 10 {
        return None;
    }
    n.text()?;
    loop {
        let at = n.1;
        let tag = n.byte()?;
        if tag == 0 {
            let list = [vec![9], string("servers")?, vec![10], 1i32.to_be_bytes().to_vec(), entry].concat();
            return Some([&data[..at], &list, &data[at..]].concat());
        }
        if n.text()? != b"servers" || tag != 9 {
            n.skip(tag, 0)?;
            continue;
        }
        let head = n.1;
        let (kind, count) = (n.byte()?, n.len()?);
        if kind != 10 && count > 0 {
            return None;
        }
        let first = n.1;
        let mut place = None;
        for _ in 0..count {
            while let t @ 1.. = n.byte()? {
                let is_ip = n.text()? == b"ip" && t == 8;
                let start = n.1;
                n.skip(t, 0)?;
                if is_ip {
                    let ip = data.get(start + 2..n.1)?;
                    if ip.eq_ignore_ascii_case(address.as_bytes()) {
                        return Some(data.into());
                    }
                    if !old.is_empty() && ip.eq_ignore_ascii_case(old.as_bytes()) {
                        place = Some((start, n.1));
                    }
                }
            }
        }
        return Some(match place {
            Some((a, b)) => [&data[..a], &string(address)?, &data[b..]].concat(),
            None => [&data[..head], &[10], &i32::try_from(count + 1).ok()?.to_be_bytes(), &entry, &data[first..]].concat(),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn liste() {
        let has = |d: &[u8], s: &str| d.windows(s.len()).filter(|w| *w == s.as_bytes()).count();
        let empty = [10, 0, 0, 0];
        let a = edit(&empty, "", "Psychose", "a.de:25570").unwrap();
        // genau das Format von Minecraft
        assert_eq!(a, b"\x0a\0\0\x09\0\x07servers\x0a\0\0\0\x01\x08\0\x04name\0\x08Psychose\x08\0\x02ip\0\x0aa.de:25570\0\0");
        assert_eq!(edit(&a, "", "Psychose", "A.de:25570").unwrap(), a, "nicht doppelt");
        let b = edit(&a, "", "Zwei", "b.de").unwrap();
        assert!(has(&b, "a.de:25570") == 1 && has(&b, "b.de") == 1);
        let c = edit(&b, "a.de:25570", "Psychose", "neu.de").unwrap();
        assert!(has(&c, "a.de:25570") == 0 && has(&c, "neu.de") == 1 && has(&c, "b.de") == 1);
        assert_eq!(first(&b), Some(("Zwei".into(), "b.de".into())));
        assert!(first(&empty).is_none() && first(&b[..40]).is_none());
        assert!(edit(b"\x0a\0\0\x09\0\x07servers\0\0\0\0\0\0", "", "P", "a.de").is_some_and(|d| has(&d, "a.de") == 1));
        for n in 0..b.len() - 1 {
            assert!(edit(&b[..n], "", "P", "c.de").is_none(), "abgeschnitten bei {n}");
        }
    }
}
