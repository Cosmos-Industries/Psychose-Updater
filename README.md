# Psychose-Updater
Ein automatischer Updater für das Client Modpack der TGI, für Windows und Linux.

- [Konzept](docs/konzept.md)
- [Speicherort, Server und Spieler einrichten](docs/speicherort.md)
- `core/`: der Kern, auch als Befehl `psychose` für Server und Admin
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
