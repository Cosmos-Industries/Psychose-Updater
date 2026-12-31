# Psychose-Updater
Ein automatischer Updater für das Client Modpack der TGI, für Windows und Linux.

Er richtet das Modpack im vorhandenen Launcher ein, hält es bei jedem Spielstart aktuell und trägt den Server in die Serverliste ein. Tasten, Configs, Welten und eigene Mods bleiben erhalten.

Das Modpack und neue Versionen des Updaters kommen wahlweise von GitHub oder von einem eigenen Webserver mit https, der nicht der Minecraft-Server sein muss.

**Stand:** Alpha. Unter Linux durchgespielt. Die App unter Windows, echte Launcher, echtes GitHub, ein eigener Server mit echter Domain und ein echter Tunnel sind noch nicht ausprobiert. Fertige Pakete gibt es als Alpha unter [Releases](https://github.com/Cosmos-Industries/Psychose-Updater/releases).

Webseite mit Downloads und Doku: https://cosmos-industries.github.io/Psychose-Updater/ (Deutsch und Englisch)

## Für Spieler

1. App öffnen und die Einladung vom Admin einfügen.
2. Bei mehreren Launchern einen auswählen, sonst geht es sofort los. Modrinth, CurseForge und einige andere brauchen einmal den Import einer kleinen Datei, die App zeigt sie an.
3. Spielen. Updates kommen von selbst, umziehen geht später jederzeit.

Klappt etwas nicht, sagt die App warum und bietet „Fehler melden“ an. Wünsche und Lob gehen über Einstellungen, „Feedback geben“.

## Für den Admin

Modpack als `.mrpack` exportieren und entweder auf GitHub als Release hochladen oder in der App auf dem eigenen Server veröffentlichen. Die Einrichtung steht Schritt für Schritt in der [Anleitung für den Server-Admin](docs/server-admin.md).

## Mehr

- [Konzept](docs/konzept.md)
- [Speicherort, Server und Spieler einrichten](docs/speicherort.md) ([English](docs/en/storage.md))
- [Änderungen](docs/aenderungen.md) ([Changelog](docs/en/changelog.md))
- `core/`: der Kern, auch als Befehl `psychose` für Server und Admin
- `core/helfer/`: die Starthilfe, die den Updater vor dem Spiel startet. Nach Änderungen `core/helfer/bauen.sh` ausführen
- `app/`: die App mit Oberfläche (Tauri 2)
- `seite/`: die Webseite. `python3 seite/bauen.py _site` baut sie, GitHub stellt sie nach jedem Merge online
- `ui/`: die Oberfläche. `ui/index.html` lässt sich direkt im Browser öffnen und zeigt dann Beispieldaten

## App bauen

Braucht Rust, unter Linux auch die [Pakete von Tauri](https://v2.tauri.app/start/prerequisites/#linux).

```bash
cd app && cargo run
```

```bash
cd app && npx @tauri-apps/cli@2 build
```

Steht in `core/vorgabe.txt` der Inhalt der `psychose-config.txt` aus dem Admin-Bereich, reicht den Spielern der kurze Einladungscode. Fertige Pakete für Tests hängen auf GitHub am Workflow „App“.

## Schutz vor Geheimnissen

Einmal je Rechner einschalten, danach verhindert git Commits und Pushes mit Tokens, Webhooks oder Schlüsseln:

```bash
git config core.hooksPath .githooks
```

GitHub sucht zusätzlich in jedem Pull Request, dann läge das Geheimnis aber schon dort.

## Neue Version herausgeben

1. Nummer in `app/Cargo.toml` und `app/Cargo.lock` (App) oder `core/Cargo.toml` und den beiden `Cargo.lock` (Server) erhöhen, zum Beispiel auf `0.1.1`.
2. In `docs/aenderungen.md` und `docs/en/changelog.md` oben einen Abschnitt schreiben, `## App 0.1.1` oder `## Server 0.1.1`, mit mindestens einem Punkt. Ohne ihn lehnt GitHub den Bau ab. Lokal prüft das `python3 .github/changelog.py pruefen`.
3. Auf `main` mergen. GitHub baut und testet alles und legt das Release an, wenn es die Nummer noch nicht gibt. Ob es eine Alpha ist, steht oben in `.github/workflows/release.yml`.
4. Apps und Server erneuern sich danach von selbst. Das geht nur, solange dieses Repo öffentlich ist.
