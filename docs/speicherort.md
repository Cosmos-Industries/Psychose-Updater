# Speicherort einrichten

Der Speicherort ist der Platz, von dem Spieler und Minecraft-Server das Modpack und neue Versionen des Updaters laden. Diese Seite ist das Nachschlagewerk zu allen Wegen. Wer nur loslegen will, nimmt die [Anleitung für den Server-Admin](server-admin.md). Alles hier ist eine Alpha. Der eigene Server ist noch nicht mit einer echten Domain im Internet ausprobiert.

## Die Wege im Vergleich

So sehen die Adressen aus:

- GitHub-Release: `release:besitzer/repo`
- Eigener Server: `https://pack.example.de`
- Webspace: `https://example.de/pack`
- GitHub-Branch: `github:besitzer/repo`

| | GitHub-Release | Eigener Server | Webspace mit Ordner / SFTP | GitHub-Branch |
|---|---|---|---|---|
| Du brauchst | GitHub-Konto | Server mit Domain und https | Webspace mit https | GitHub-Konto und Token |
| Veröffentlichen | Release auf GitHub | App oder Befehl | App oder Befehl, dann selbst hochladen | App oder Befehl |
| Unterschrift des Admins | nein | ja | ja | ja |
| Größte Datei | Grenze von GitHub | 512 MB | 512 MB | 95 MB |
| Neue Version sichtbar | sofort | sofort | nach dem Hochladen | nach bis zu 5 Minuten |

In allen Fällen ist das Modpack öffentlich lesbar. In der App wählst du unter „Speicherort“ zwischen „GitHub“, „Eigener Server“ und „Ordner / SFTP“.

## GitHub-Release

Der Admin hängt eine `.mrpack`-Datei an ein Release, das neueste gilt, auch Alpha und Beta. Alle Schritte stehen in der [Anleitung](server-admin.md). Es gibt **keine Unterschrift** des Admins: Geschützt ist das Modpack durch das GitHub-Konto und die Prüfsummen. Den Changelog liefert der Text des Releases.

## Eigener Server

Der Webserver kann ganz getrennt vom Minecraft-Server sein, so wie GitHub es auch ist: ein Webspace, ein NAS oder ein kleiner VPS. Bedingungen:

- **https mit gültigem Zertifikat**, zum Beispiel von Let's Encrypt. Ohne https nimmt der Updater die Adresse nicht an.
- **Von außen erreichbar**, für alle Spieler und für den Minecraft-Server.
- Leitet dein Tunnel nur den Minecraft-Port weiter, braucht der Download einen zweiten Weg.

Jede Version ist mit dem Schlüssel des Admins unterschrieben. Wer den Webserver übernimmt, kann deshalb keine fremden Mods verteilen.

### Variante 1: psychose serve

`psychose serve` nimmt Veröffentlichungen direkt an. Es lauscht nur auf `127.0.0.1:8787`, davor gehört ein Webserver mit https. Die Beispiele sind für Linux, das Programm `psychose` kommt aus dem Server-Paket.

**1. Öffentlichen Schlüssel holen.** Er ist der Teil hinter dem `#` in der langen Einladung aus der App (bei mehreren Admins alle, mit Komma getrennt). Ohne App zeigt ihn `psychose keygen`. Er ist nicht geheim.

**2. Token erzeugen.** Er erlaubt das Hochladen und braucht mindestens 24 Zeichen. Er kommt in eine Datei, die nur `root` lesen kann, nicht in die Befehlszeile, wo ihn andere sehen können.

```bash
sudo install -m 755 psychose /usr/local/bin/psychose
sudo useradd --system --create-home --home-dir /srv/psychose psychose
sudo sh -c 'umask 077; echo "PSYCHOSE_TOKEN=$(openssl rand -hex 32)" > /etc/psychose.env'
sudo cat /etc/psychose.env
```

Den angezeigten Wert hinter dem `=` trägst du in der App bei „Zugangstoken“ ein.

**3. Als Dienst starten.** Datei `/etc/systemd/system/psychose.service`:

```ini
[Unit]
Description=Psychose Updater, Pack-Server
After=network-online.target
Wants=network-online.target

[Service]
User=psychose
EnvironmentFile=/etc/psychose.env
ExecStart=/usr/local/bin/psychose serve --dir /srv/psychose --key OEFFENTLICHER_SCHLUESSEL
Restart=on-failure

[Install]
WantedBy=multi-user.target
```

```bash
sudo systemctl daemon-reload
sudo systemctl enable --now psychose
```

**4. https davor.** Mit Caddy reicht das, das Zertifikat holt Caddy selbst:

```
pack.example.de {
    reverse_proxy 127.0.0.1:8787
}
```

Mit nginx muss `client_max_body_size` erhöht werden, sonst scheitert das Hochladen mit Fehler 413. Die Zertifikate holst du zum Beispiel mit certbot.

```nginx
server {
    listen 443 ssl;
    server_name pack.example.de;
    ssl_certificate     /etc/letsencrypt/live/pack.example.de/fullchain.pem;
    ssl_certificate_key /etc/letsencrypt/live/pack.example.de/privkey.pem;

    client_max_body_size 512m;

    location / {
        proxy_pass http://127.0.0.1:8787;
        proxy_request_buffering off;
        proxy_read_timeout 600s;
    }
}
```

**5. In der App** unter „Speicherort“ „Eigener Server“ wählen, „Adresse“ und „Zugangstoken“ eintragen, speichern und „Verbindung testen“.

**Neue Version von `psychose serve`:** Der Dienst erneuert sich nicht selbst. Tausche `/usr/local/bin/psychose` gegen die neue Datei aus und starte ihn mit `sudo systemctl restart psychose` neu. Die App ab 0.2.0 braucht dort auch mindestens 0.2.0.

### Variante 2: Webspace mit Ordner / SFTP

Hier läuft kein Programm auf dem Server. Er liefert nur Dateien aus. In der App wählst du „Ordner / SFTP“, trägst „Öffentliche Adresse“ und mit „Ordner wählen“ einen Ordner auf deinem PC ein, veröffentlichst und lädst den Inhalt mit SFTP, FTP oder rsync hoch. Ist der Ordner schon der Webordner, entfällt das Hochladen.

- **Reihenfolge:** zuerst die Ordner (`packs`, `app`, `versions`, `files`), **ganz am Ende** `latest.json`, `app.json` und `server-app.json`. Sonst suchen Apps Dateien, die noch nicht da sind.
- **Den Ordner behalten.** Er ist die Grundlage für den nächsten Vergleich und den Changelog.
- **Feste Pfade.** `https://deine-adresse/latest.json` muss genau diese Datei liefern. Freigabelinks von Nextcloud, Dropbox oder Google Drive funktionieren deshalb **nicht**, außer die Dateien liegen dort unter solchen festen Pfaden.

Die drei `.json`-Dateien sollen nicht zwischengespeichert werden, sonst sehen Spieler neue Versionen spät. Hier sind Beispiele, das Zertifikat richtest du wie oben ein.

**nginx:**

```nginx
server {
    listen 443 ssl;
    server_name pack.example.de;
    ssl_certificate     /etc/letsencrypt/live/pack.example.de/fullchain.pem;
    ssl_certificate_key /etc/letsencrypt/live/pack.example.de/privkey.pem;
    root /var/www/psychose;

    location ~ ^/(latest|app|server-app)\.json$ {
        add_header Cache-Control "no-cache";
    }
}
```

**Apache**, braucht das Modul `headers`. Auf einem Webspace gehört der Teil `<FilesMatch>` in eine `.htaccess` im Pack-Ordner:

```apache
<VirtualHost *:443>
    ServerName pack.example.de
    DocumentRoot /var/www/psychose
    SSLEngine on
    SSLCertificateFile    /etc/letsencrypt/live/pack.example.de/fullchain.pem
    SSLCertificateKeyFile /etc/letsencrypt/live/pack.example.de/privkey.pem

    <FilesMatch "^(latest|app|server-app)\.json$">
        Header set Cache-Control "no-cache"
    </FilesMatch>
</VirtualHost>
```

**Caddy:**

```
pack.example.de {
    root * /var/www/psychose
    @index path /latest.json /app.json /server-app.json
    header @index Cache-Control no-cache
    file_server
}
```

### Aufbau am Speicherort

```
latest.json                          neueste Version des Modpacks, unterschrieben
packs/<nummer>-<zufall>/<name>.mrpack
versions/… und files/…               beim Veröffentlichen aus einer Instanz
app.json                             Pakete der App, unterschrieben
server-app.json                      Programm für den Server, unterschrieben
app/<version>-<zufall>/<datei>
```

## GitHub-Branch

Die unterschriebenen Versionen können auch im Branch eines öffentlichen Repos liegen. Das Repo darf leer sein. Unter GitHub, Settings, Developer settings brauchst du einen „Fine-grained token“: nur dieses Repo, Berechtigung „Contents: Read and write“. Die Adresse ist `github:besitzer/repo`. GitHub hält Dateien bis zu 5 Minuten im Zwischenspeicher.

## Schlüssel und Unterschrift

Die App legt den Admin-Schlüssel beim ersten Festlegen des Codes an. Ohne App geht es so:

```bash
psychose keygen
```

Das fragt einen Code ab (mindestens 8 Zeichen) und legt `admin.key.json` an. Der angezeigte öffentliche Schlüssel gehört hinter das `#` der Einladung. Die Datei bleibt geheim, gehört nicht auf den Webserver und braucht eine Sicherung: Ohne sie kann niemand Updates veröffentlichen, die die Spieler annehmen.

## Befehle statt App

Das Programm `psychose` liegt im Server-Paket (selbst bauen: `cargo build --release` im Ordner `core`, Rust ab 1.89). Den Code fragt es ab, oder es liest ihn aus `PSYCHOSE_CODE`. Zum Hochladen auf einen Server braucht es `PSYCHOSE_TOKEN`. So landet der Token nicht im Verlauf der Shell:

```bash
read -rs PSYCHOSE_TOKEN && export PSYCHOSE_TOKEN
```

**Eine `.mrpack` veröffentlichen.** Die Version steht im Modpack, `--version` überschreibt sie. Eine Regel-Datei ist nicht nötig.

```bash
psychose publish --mrpack pack.mrpack --to https://pack.example.de --key admin.key.json --notes "Kurzer Text"
```

**In einen Ordner schreiben** und selbst hochladen:

```bash
psychose publish --mrpack pack.mrpack --to https://example.de/pack --folder ./pack --version 4.3
```

**Aus einer Instanz veröffentlichen.** Dafür `core/pack-regeln.beispiel.toml` als `pack-regeln.toml` kopieren und anpassen.

```bash
psychose publish --source /pfad/zur/instanz --to https://pack.example.de --version 4.2
```

Genau eins von `--mrpack` und `--source` gehört dazu.

**App und Server-Programm übernehmen.** Kopiert die neueste Version aus den Releases des Updaters auf GitHub, prüft die Prüfsummen, unterschreibt und lädt hoch. Mit `--folder` landet alles im Ordner.

```bash
psychose mirror --to https://pack.example.de --key admin.key.json
```

Gibt es mehrere Admins, braucht der Befehl die `pack-regeln.toml` mit ihren Schlüsseln (`--rules`), sonst erkennt er deren Unterschrift nicht.

**Den Server starten** (siehe oben):

```bash
psychose serve --dir /srv/psychose --key OEFFENTLICHER_SCHLUESSEL
```

## Speicherort wechseln

Von GitHub zum eigenen Server und zurück geht es genauso:

1. Alle brauchen zuerst eine App-Version, die den neuen Ort kennt. Sie kommt von selbst aus den Releases des Updaters. Der Server erneuert sein Programm beim Neustart.
2. Am **neuen** Ort frisch veröffentlichen. Eine alte Version, die dort noch liegt, reicht nicht.
3. Die neue Einladung aus der App an alle Spieler schicken. Sie tragen sie unter „Einstellungen“ beim Modpack über „Ändern“ ein.
4. Die neue Einladung auch in das Startskript des Minecraft-Servers setzen.

## Grenzen

- Die meisten Mods kommen weiterhin von Modrinth, das Modpack nennt nur die Links. Minecraft-Server und Spieler müssen Modrinth erreichen.
- `http://` ohne s ist nicht erlaubt, außer auf dem eigenen Rechner.
- Eine Datei darf auf dem eigenen Server höchstens 512 MB groß sein, in einem GitHub-Branch 95 MB.

## Spieler

In der App beim ersten Start die Einladung einfügen, die der Admin unter „Speicherort“ kopiert. Sie sieht so aus: `https://pack.example.de#OEFFENTLICHER_SCHLUESSEL`. Ohne App geht es mit Befehlen:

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

Der Befehl legt auch die Mod `psychose-server.jar` in den Server. Sie nennt den Apps über den Minecraft-Port die Version des Servers. NeoForge wird nicht installiert, der Befehl nennt nur die nötige Version.

**Hinweis, wenn etwas nicht passt.** Weicht beim Spieler eine Mod ab, die Client und Server beide brauchen, nennt der Updater sie und sagt, wer hinterherhängt. Reine Client- oder Server-Mods, optionale Mods und Configs zählen nicht. Gesperrt wird nichts, Einzelspieler geht immer. Ohne Meldung vergleicht er mit der neuesten veröffentlichten Version.

## Serveradresse und Neustarts

Bei einer `.mrpack` (GitHub-Release oder eigener Server) kommt die Adresse aus der Serverliste im Modpack. Neustartzeiten, eine andere Adresse, Kategorien und optionale Mods stehen freiwillig in `config/psychose-regeln.toml` im Modpack, nach dem Vorbild von `core/pack-regeln.beispiel.toml`. `name`, `minecraft` und `neoforge` sind dort nicht nötig. Beim Veröffentlichen aus einer Instanz stehen die Angaben in der App unter „Speicherort“ oder in `pack-regeln.toml`:

```toml
[server]
address = "mc.example.de:25565"
name = "Psychose"
restarts = ["04:00", "16:00"]
zone = "Europe/Berlin"
```

**Die Adresse ist im Pack öffentlich lesbar.** Bei einem Server zu Hause ist das der eigene Anschluss, deshalb am besten eine Whitelist einschalten. SRV-Einträge werden für den Status nicht aufgelöst, dann den Port mit angeben. Den Neustart selbst führt weiter euer Server aus, die App zeigt nur die Zeiten.

## Fehlerberichte, Feedback und App-Versionen

Berichte kommen über den Minecraft-Port beim Server an, siehe [Anleitung für den Server-Admin](server-admin.md#3-minecraft-server). Aufgehoben werden höchstens 200 Stück mit je 512 KB. Lesen kann sie nur der Admin, in der App unter „Berichte“. Texte sind auf 2000 Zeichen begrenzt, Steuerzeichen werden vor dem Senden und noch einmal beim Admin entfernt.

Wer `psychose serve` nutzt, kann Berichte auch dorthin schicken lassen. Dann kommen Adresse und Token in der App unter „Eigener Server für Berichte“ hin. Erreicht die App keinen der beiden Wege, bekommt der Spieler eine Datei zum Weitergeben.

App und Server-Programm suchen neue Versionen in den Releases des Updaters und am eigenen Speicherort. Die neuere gewinnt, bei Gleichstand der eigene Server. Unter „App für die Spieler“ holt „Von GitHub übernehmen“ die neuesten Versionen auf deinen Server, „Dateien wählen“ verteilt eigene Pakete. Auf einem GitHub-Repo brauchst du dafür einen „Fine-grained token“ mit „Contents: Read and write“.
