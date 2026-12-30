//! Fragt den Minecraft-Server direkt nach seinem Status, wie die Serverliste im Spiel.
use crate::pruefen::plain;
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::{io::{Read, Write}, net::{TcpStream, ToSocketAddrs}, time::{Duration, Instant}};

/// Der Minecraft-Server der Gruppe, vom Admin eingetragen
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GameServer {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub address: String,
    /// tägliche Neustarts, zum Beispiel "04:00"
    #[serde(default)]
    pub restarts: Vec<String>,
    /// Zeitzone der Neustarts, zum Beispiel "Europe/Berlin"
    #[serde(default)]
    pub zone: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Status {
    pub online: u64,
    pub max: u64,
    pub names: Vec<String>,
    pub version: String,
    pub ping: u64,
}

impl GameServer {
    pub fn is_empty(&self) -> bool {
        self.address.is_empty()
    }

    pub fn check(&self) -> Result<()> {
        if !self.is_empty() {
            split(&self.address)?;
        }
        for t in &self.restarts {
            let ok = t.len() == 5 && t.split_once(':').is_some_and(|(h, m)| h.parse::<u8>().is_ok_and(|h| h < 24) && m.len() == 2 && m.parse::<u8>().is_ok_and(|m| m < 60));
            if !ok {
                bail!("„{t}“ ist keine Uhrzeit. Schreibe sie so: 04:00");
            }
        }
        Ok(())
    }
}

fn split(address: &str) -> Result<(&str, u16)> {
    let (host, port) = address.rsplit_once(':').unwrap_or((address, "25565"));
    if host.is_empty() || !host.chars().all(|c| c.is_ascii_alphanumeric() || ".-".contains(c)) {
        bail!("„{address}“ ist keine Serveradresse. Beispiel: mc.example.de oder mc.example.de:25570");
    }
    Ok((host, port.parse().ok().filter(|p| *p > 0).with_context(|| format!("Der Port in „{address}“ ist ungültig"))?))
}

fn varint(mut n: u32, out: &mut Vec<u8>) {
    while n > 0x7f {
        out.push(n as u8 | 0x80);
        n >>= 7;
    }
    out.push(n as u8);
}

pub(crate) fn read_varint(r: &mut impl Read) -> Result<usize> {
    let mut n = 0u32;
    for i in 0..5 {
        let mut b = [0];
        r.read_exact(&mut b)?;
        n |= u32::from(b[0] & 0x7f) << (7 * i);
        if b[0] < 0x80 {
            return Ok(n as usize);
        }
    }
    bail!("Ungültige Antwort")
}

pub(crate) fn connect(address: &str, wait: Duration) -> Result<TcpStream> {
    let (host, port) = split(address)?;
    let addrs = (host, port).to_socket_addrs().with_context(|| format!("{host} wurde nicht gefunden"))?;
    let mut last = None;
    for a in addrs {
        match TcpStream::connect_timeout(&a, wait) {
            Ok(s) => {
                s.set_read_timeout(Some(wait))?;
                s.set_write_timeout(Some(wait))?;
                return Ok(s);
            }
            Err(e) => last = Some(e),
        }
    }
    Err(last.map_or_else(|| anyhow::anyhow!("{host} wurde nicht gefunden"), Into::into))
}

/// Ein Paket, wie Minecraft es schickt: Länge und Inhalt
pub(crate) fn frame(body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(body.len() + 3);
    varint(body.len() as u32, &mut out);
    out.extend(body);
    out
}

/// Erstes Paket jeder Statusabfrage
pub(crate) fn handshake(address: &str) -> Result<Vec<u8>> {
    let (host, port) = split(address)?;
    let mut hello = vec![0];
    varint(767, &mut hello); // Protokoll von 1.21.1
    varint(host.len() as u32, &mut hello);
    hello.extend(host.as_bytes());
    hello.extend(port.to_be_bytes());
    hello.push(1);
    Ok(frame(&hello))
}

pub fn ask(address: &str, wait: Duration) -> Result<Status> {
    let start = Instant::now();
    let mut s = connect(address, wait)?;
    let mut ping = start.elapsed();
    let mut out = handshake(address)?;
    out.extend([1, 0]);
    s.write_all(&out)?;
    let len = read_varint(&mut s)?;
    if len > 1 << 20 {
        bail!("Ungültige Antwort");
    }
    let mut body = vec![0; len];
    s.read_exact(&mut body)?;
    let mut r = &body[..];
    if read_varint(&mut r)? != 0 {
        bail!("Ungültige Antwort");
    }
    let n = read_varint(&mut r)?;
    let v: serde_json::Value = serde_json::from_slice(r.get(..n).context("Ungültige Antwort")?)?;
    // Hinter einem Tunnel misst der Verbindungsaufbau nur den Weg bis zum Tunnel, deshalb fragt ein Ping den Server selbst
    let mut pong = [0; 10];
    let sent = Instant::now();
    if s.write_all(&frame(&[1, 0, 0, 0, 0, 0, 0, 0, 1])).and_then(|()| s.read_exact(&mut pong)).is_ok() && pong[..2] == [9, 1] {
        ping = sent.elapsed();
    }
    let p = &v["players"];
    let names = p["sample"].as_array().into_iter().flatten().filter_map(|x| x["name"].as_str()).filter(|n| !n.is_empty() && *n != "Anonymous Player").take(100).map(|n| plain(n, 40, false));
    Ok(Status { online: p["online"].as_u64().unwrap_or(0), max: p["max"].as_u64().unwrap_or(0), names: names.collect(), version: plain(v["version"]["name"].as_str().unwrap_or(""), 60, false), ping: ping.as_millis() as u64 })
}
