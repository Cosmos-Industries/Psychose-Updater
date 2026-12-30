# Anleitung für den Server-Admin

Am Ende laden alle Spieler das Modpack von GitHub, der Server holt sich seine Mods beim Neustart und Feedback landet bei dir. Dauert einmalig etwa eine halbe Stunde.

Gebraucht werden: die App (Client-Release), das Programm `psychose` (Server-Release), ein GitHub-Konto und deine Instanz mit dem Modpack.

## 1. GitHub-Repo für das Modpack

1. Ein neues, **öffentliches** Repo anlegen, zum Beispiel `psychose-pack`. Es darf leer sein. Es ist nicht das Repo mit dem Programm.
2. Unter GitHub, Settings, Developer settings einen „Fine-grained token“ erstellen: nur dieses Repo, „Contents: Read and write“.

Alles im Modpack ist für jeden lesbar, auch die Configs und die Serveradresse. Passwörter gehören dort nicht hinein. Findet der Updater eindeutige Zugangsdaten (GitHub-Token, Discord-Webhook, Schlüssel), bricht er ab und lädt nichts hoch. Bei Verdacht auf ein Passwort warnt er. Verlass dich nicht nur darauf, sondern sieh die Configs selbst durch.

## 2. App als Admin einrichten

1. App öffnen, **Strg+Umschalt+A** drücken und einen Code mit mindestens 8 Zeichen festlegen.
2. Unter „Speicherort“ eintragen: `github:besitzer/psychose-pack`, den Token, die Serveradresse und die Neustartzeiten.
3. **Die Schlüsseldatei sichern**, zum Beispiel auf einem USB-Stick. Ohne sie und den Code kann niemand mehr Updates veröffentlichen. Wird sie gestohlen, brauchen alle eine neue Einladung.
4. Unter „Veröffentlichen“ die Instanz wählen, Änderungen ansehen, veröffentlichen.
5. Unter „Speicherort“ die Einladung kopieren und an die Spieler schicken.

## 3. Minecraft-Server

Den Befehl aus der App („Befehl für den Minecraft-Server“) ins Startskript setzen, vor den eigentlichen Start:

```bash
./psychose update --side server --dir /pfad/zum/server --from github:besitzer/psychose-pack --key OEFFENTLICHER_SCHLUESSEL || echo "Update nicht möglich, starte mit der alten Version"
```

- Beim ersten Mal vorher eine Kopie des Serverordners machen. Der Updater hebt ersetzte Mods auf, sichert aber **nicht** die Welt.
- NeoForge installiert der Befehl nicht. Er nennt die nötige Version.
- Die Neustarts macht weiter euer Server selbst. Die Zeiten in der App sind nur die Anzeige für die Spieler.

## 4. Berichte und Feedback (empfohlen)

Dafür läuft `psychose serve` dauerhaft auf eurem Server. Ohne das bekommen Spieler nur eine Datei, die sie dir selbst schicken.

Einen langen zufälligen Token ausdenken, mindestens 24 Zeichen, und in `/etc/psychose.env` ablegen, lesbar nur für root:

```
PSYCHOSE_TOKEN=hier-der-lange-zufaellige-token
```

`/etc/systemd/system/psychose.service`:

```ini
[Unit]
Description=Psychose Berichte
After=network-online.target

[Service]
EnvironmentFile=/etc/psychose.env
ExecStart=/opt/psychose/psychose serve --dir /var/lib/psychose --key OEFFENTLICHER_SCHLUESSEL
DynamicUser=yes
StateDirectory=psychose
Restart=on-failure

[Install]
WantedBy=multi-user.target
```

```bash
systemctl enable --now psychose
```

Davor gehört ein Webserver mit https, zum Beispiel Caddy:

```
berichte.example.de {
    reverse_proxy 127.0.0.1:8787
}
```

In der App unter „Speicherort“, „Server für Berichte“ die Adresse und denselben Token eintragen und einmal neu veröffentlichen. Mit `PSYCHOSE_TOKEN` im Startskript aus Schritt 3 meldet der Server außerdem seine Version. Dann sehen die Spieler, wenn ihre Mods nicht passen.

## 5. Neue Version der App verteilen

Die Dateien `-setup.exe` und `.AppImage` aus dem Client-Release laden und in der App unter „Speicherort“, „App für die Spieler“ auswählen. Installierte Apps erneuern sich danach von selbst. Dort stehen auch die Download-Links für neue Spieler.

Ein Rückgang auf eine ältere App ist nicht vorgesehen, dafür braucht es eine neue Nummer.

## 6. Discord (freiwillig)

In Discord beim Kanal unter Integrationen einen Webhook anlegen und in der App unter „Speicherort“ eintragen. Jede neue Version des Modpacks wird dort gemeldet.

## Wo was Geheimes liegt

| Was | Wo | Geschützt durch |
|---|---|---|
| Admin-Schlüssel | nur auf deinem PC | deinen Code |
| GitHub-Token, Webhook, Zugang für Berichte | nur auf deinem PC | den Admin-Schlüssel |
| `PSYCHOSE_TOKEN` | nur auf dem Server | Rechte der Datei, nur root |

Nichts davon steht im Programm, in einem Repo oder in der Einladung. Der Schlüssel in der Einladung ist der öffentliche Teil und darf jeder sehen. Ist ein Zugang doch einmal öffentlich geworden: sofort sperren und neu anlegen, Löschen allein reicht nicht.

## Wenn etwas klemmt

| Meldung | Ursache |
|---|---|
| „… ist privat“ | Das Pack-Repo muss öffentlich sein |
| „verweigert den Zugriff“ | Der Token hat kein Schreibrecht auf „Contents“ oder ist abgelaufen |
| Spieler sehen die neue Version nicht | GitHub braucht bis zu 5 Minuten |
| Eine Mod ist nicht bei Modrinth | In „Veröffentlichen“ entscheiden: Link, selbst hochladen (nur mit Erlaubnis) oder nicht mitliefern |
