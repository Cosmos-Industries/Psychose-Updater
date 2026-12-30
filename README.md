# Psychose-Updater
Ein automatischer Updater für das Client Modpack der TGI, für Windows und Linux.

Er richtet das Modpack im vorhandenen Launcher ein, hält es bei jedem Spielstart aktuell und trägt den Server in die Serverliste ein. Tasten, Configs, Welten und eigene Mods bleiben erhalten.

**Stand:** Unter Linux durchgespielt. Die App unter Windows, echte Launcher und das Veröffentlichen auf GitHub sind noch nicht ausprobiert. Eine offizielle Version gibt es noch nicht.

## Für Spieler

1. App öffnen und die Einladung vom Admin einfügen.
2. Bei mehreren Launchern einen auswählen, sonst geht es sofort los. Modrinth, CurseForge und einige andere brauchen einmal den Import einer kleinen Datei, die App zeigt sie an.
3. Spielen. Updates kommen von selbst, umziehen geht später jederzeit.

Klappt etwas nicht, sagt die App warum und bietet „Fehler melden“ an.

## Für den Admin

1. Ein öffentliches GitHub-Repo für das Modpack anlegen und einen Token dafür erstellen, siehe [Anleitung](docs/speicherort.md#möglichkeit-a-github).
2. In den Einstellungen fünfmal auf die Versionszeile klicken und einen Code festlegen. Den Schlüssel danach sichern.
3. Unter „Speicherort“ Repo, Token, Serveradresse und Neustartzeiten eintragen.
4. Veröffentlichen und die Einladung an die Spieler schicken.
5. Den angezeigten Befehl in das Startskript des Minecraft-Servers einbauen.

## Mehr

- [Konzept](docs/konzept.md)
- [Speicherort, Server und Spieler einrichten](docs/speicherort.md)
- `core/`: der Kern, auch als Befehl `psychose` für Server und Admin
- `core/helfer/`: die Starthilfe, die den Updater vor dem Spiel startet. Nach Änderungen `core/helfer/bauen.sh` ausführen
- `app/`: die App mit Oberfläche (Tauri 2)
- `ui/`: die Oberfläche. `ui/index.html` lässt sich direkt im Browser öffnen und zeigt dann Beispieldaten

## App bauen

Braucht Rust, unter Linux auch die [Pakete von Tauri](https://v2.tauri.app/start/prerequisites/#linux).

```bash
cd app && cargo run
```

```bash
cd app && npx @tauri-apps/cli@2 build
```

Mit `PSYCHOSE_DEFAULT_FROM` und `PSYCHOSE_DEFAULT_KEYS` beim Bauen ist das Modpack schon eingetragen, dann brauchen die Spieler keine Einladung. Fertige Pakete für Tests hängen auf GitHub am Workflow „App“.
