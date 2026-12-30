# Speicherort einrichten

Der Updater kann das Pack aus einem öffentlichen GitHub-Repo oder von einem eigenen Webserver laden. Für Spieler ist beides gleich, nur die Adresse ist anders. Ein Wechsel ist möglich: erst am neuen Ort veröffentlichen, dann die Adresse bei allen umstellen.

| | GitHub | Eigener Webserver |
|---|---|---|
| Adresse | `github:besitzer/repo` | `https://pack.example.de` |
| Kosten | keine | Server und Domain |
| Größte Datei | 95 MB | 512 MB |
| Neue Version sichtbar | nach bis zu 5 Minuten | sofort |

In beiden Fällen ist das Pack öffentlich lesbar. Jede Version ist mit dem Schlüssel des Admins unterschrieben. Wer nur den Speicherort übernimmt, kann deshalb keine fremden Mods verteilen.

Es gibt noch kein fertiges Programm zum Herunterladen. Bis dahin baut `cargo build --release` im Ordner `core` die Datei `psychose` (Rust ab 1.89).

## Einmalig für den Admin

```bash
psychose keygen
```

Das fragt einen Code ab und legt `admin.key.json` an. Der angezeigte öffentliche Schlüssel kommt zu den Spielern. Die Datei selbst bleibt geheim und braucht eine Sicherung: Ohne sie kann niemand Updates veröffentlichen, die die Spieler annehmen.

Danach `core/pack-regeln.beispiel.toml` als `pack-regeln.toml` kopieren und anpassen.

## Möglichkeit A: GitHub

1. Ein neues, **öffentliches** Repo nur für die Pack-Dateien anlegen. Es darf leer sein.
2. Unter GitHub, Settings, Developer settings einen „Fine-grained token“ erstellen: nur dieses Repo, Berechtigung „Contents: Read and write“.
3. Den Token als Umgebungsvariable `PSYCHOSE_TOKEN` setzen und veröffentlichen:

```bash
psychose publish --source /pfad/zur/instanz --to github:besitzer/repo --version 4.2 --notes "Kurzer Text"
```

## Möglichkeit B: Eigener Webserver

**Mit dem eingebauten Server.** Er nimmt Veröffentlichungen direkt an. Auf dem Server einen langen zufälligen Token (mindestens 24 Zeichen) als `PSYCHOSE_TOKEN` setzen und starten:

```bash
psychose serve --dir /srv/psychose --key OEFFENTLICHER_SCHLUESSEL
```

Er lauscht nur auf `127.0.0.1:8787`. Davor gehört ein Webserver mit https, zum Beispiel Caddy:

```
pack.example.de {
    reverse_proxy 127.0.0.1:8787
}
```

Bei nginx muss `client_max_body_size` erhöht werden. Der Admin setzt denselben Token und veröffentlicht mit:

```bash
psychose publish --source /pfad/zur/instanz --to https://pack.example.de --version 4.2
```

**Mit vorhandenem Webspace.** `--folder` schreibt alles in einen Ordner, der dann hochgeladen wird. `latest.json` immer zuletzt hochladen und den Ordner behalten, er ist die Grundlage für den nächsten Vergleich.

```bash
psychose publish --source /pfad/zur/instanz --to https://example.de/pack --folder ./pack --version 4.2
```

## Spieler und Minecraft-Server

```bash
psychose update --dir /pfad/zur/instanz --from github:besitzer/repo --key OEFFENTLICHER_SCHLUESSEL
```

Für den Minecraft-Server kommt `--side server` dazu, am besten im Startskript vor dem eigentlichen Start. `psychose rollback --dir …` geht eine Version zurück. NeoForge selbst wird noch nicht installiert, der Befehl nennt nur die nötige Version.
