# Speicherort einrichten

Diese Seite erklärt alle Möglichkeiten. Wer nur loslegen will, nimmt die [Anleitung für den Server-Admin](server-admin.md).

## Empfohlen: Modpack als GitHub-Release

Adresse: `release:besitzer/repo`. Der Admin hängt eine `.mrpack`-Datei an ein Release, das neueste gilt, auch Alpha und Beta. Alle Schritte stehen in der [Anleitung](server-admin.md).

- Die Serveradresse kommt aus der `servers.dat` im Modpack, der Changelog aus dem Text des Releases.
- Regeln wie in `core/pack-regeln.beispiel.toml` können als `config/psychose-regeln.toml` im Modpack liegen. `name`, `minecraft` und `neoforge` sind dort nicht nötig.
- Es gibt **keine Unterschrift** des Admins. Geschützt ist das Modpack durch das GitHub-Konto und die Prüfsummen.
- Für den kurzen Einladungscode erzeugt die App `psychose-config.txt`. Ihr Inhalt kommt vor dem Bauen nach `core/vorgabe.txt`. Die Adresse steht darin nur verschlüsselt.

Die folgenden Wege laden aus der App oder per Befehl hoch und unterschreiben jede Version.

## Unterschriebene Versionen

Der Updater kann das Pack auch aus dem Branch eines öffentlichen GitHub-Repos oder von einem eigenen Webserver laden. Für Spieler ist das gleich, nur die Adresse ist anders. Ein Wechsel ist möglich: erst am neuen Ort veröffentlichen, dann die Adresse bei allen umstellen.

| | GitHub | Eigener Webserver |
|---|---|---|
| Adresse | `github:besitzer/repo` | `https://pack.example.de` |
| Kosten | keine | Server und Domain |
| Größte Datei | 95 MB | 512 MB |
| Neue Version sichtbar | nach bis zu 5 Minuten | sofort |

In beiden Fällen ist das Pack öffentlich lesbar. Jede Version ist mit dem Schlüssel des Admins unterschrieben. Wer nur den Speicherort übernimmt, kann deshalb keine fremden Mods verteilen.

Den Admin-Teil gibt es auch in der App (fünf Klicks auf die Versionszeile in den Einstellungen). Diese Seite beschreibt die Befehle. Das Programm dafür baut `cargo build --release` im Ordner `core` die Datei `psychose` (Rust ab 1.89).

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

## Spieler

In der App: beim ersten Start die Einladung einfügen, die der Admin unter „Speicherort“ kopiert. Sie sieht so aus: `github:besitzer/repo#OEFFENTLICHER_SCHLUESSEL`. Alles Weitere passiert von selbst. Ohne App geht es mit Befehlen:

```bash
psychose setup --launcher prism --einladung 'EINLADUNG'
```

`psychose launchers` zeigt, welche Launcher gefunden wurden. Eine vorhandene Instanz übernimmt `--dir /pfad/zum/spielordner` statt `--launcher`. Danach reichen:

| Befehl | Wirkung |
|---|---|
| `psychose update` | alle eingerichteten Launcher aktualisieren |
| `psychose move --from prism --to modrinth` | umziehen, die alte Instanz bleibt liegen |
| `psychose rollback --dir …` | eine Version zurück |
| `psychose drop --launcher prism` | keine Updates mehr, nichts wird gelöscht |

Tasten, Grafik, Welten, eigene Mods und selbst geänderte Configs bleiben bei allen Befehlen erhalten.

## Minecraft-Server

Am besten im Startskript vor dem eigentlichen Start:

```bash
psychose update --side server --dir /pfad/zum/server --einladung 'EINLADUNG'
```

Der Befehl legt auch die Mod `psychose-server.jar` in den Server. Sie nennt den Apps über den Minecraft-Port die Version des Servers.

**Hinweis, wenn etwas nicht passt.** Weicht beim Spieler eine Mod ab, die Client und Server beide brauchen, nennt der Updater sie und sagt, wer hinterherhängt. Reine Client- oder Server-Mods, optionale Mods und Configs zählen nicht. Gesperrt wird nichts, Einzelspieler geht immer. Ohne Meldung vergleicht er mit der neuesten veröffentlichten Version.

NeoForge wird auf dem Server nicht installiert, der Befehl nennt nur die nötige Version.

## Serveradresse und Neustarts

Bei Releases kommt die Adresse aus der Serverliste im Modpack. Neustartzeiten und eine andere Adresse stehen in `config/psychose-regeln.toml`. Bei den anderen Wegen: in der App unter „Speicherort“ oder in `pack-regeln.toml`:

```toml
[server]
address = "mc.example.de:25565"
name = "Psychose"
restarts = ["04:00", "16:00"]
zone = "Europe/Berlin"
```

**Die Adresse ist im Pack öffentlich lesbar.** Bei einem Server zu Hause ist das der eigene Anschluss, deshalb am besten eine Whitelist einschalten. SRV-Einträge werden für den Status nicht aufgelöst, dann den Port mit angeben. Den Neustart selbst führt weiter euer Server aus, die App zeigt nur die Zeiten.

## Fehlerberichte und Feedback

Sie kommen über den Minecraft-Port beim Server an, siehe [Anleitung für den Server-Admin](server-admin.md#3-minecraft-server). Aufgehoben werden höchstens 200 Stück mit je 512 KB. Lesen kann sie nur der Admin, in der App unter „Berichte“. Texte sind auf 2000 Zeichen begrenzt, Steuerzeichen werden vor dem Senden und noch einmal beim Admin entfernt.

Neue App-Versionen holen sich alle selbst aus den Releases des Updaters. Eigene Pakete verteilt der Admin in der App unter „Speicherort“, „App für die Spieler“. Dafür braucht es einen „Fine-grained token“ für das Pack-Repo mit „Contents: Read and write“.

Wer `psychose serve` nutzt, kann sie auch dorthin schicken lassen. Dann kommen Adresse und Token in der App unter „Eigener Server für Berichte“ hin. Erreicht die App keinen der beiden Wege, bekommt der Spieler eine Datei zum Weitergeben.
