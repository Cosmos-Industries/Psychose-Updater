# Anleitung für den Server-Admin

Der Psychose Updater hält das Modpack bei allen Spielern und auf dem Server aktuell. Du exportierst das Modpack und veröffentlichst es auf GitHub oder auf deinem eigenen Server, den Rest macht das Programm. Das hier ist eine **Alpha zum Testen**. Die Einrichtung dauert einmalig etwa 20 Minuten, mit eigenem Server etwas länger.

Du brauchst:

- die App `…-setup.exe` (Windows) oder `….AppImage` (Linux)
- das Programm für den Server: `psychose-server-linux-x64.tar.gz` oder `psychose-server-windows-x64.zip`
- ein GitHub-Konto **oder** einen Webserver mit https
- einen Launcher, der `.mrpack` exportiert, zum Beispiel Prism oder die Modrinth App

**Vorher:** Teste auf einer Kopie des Serverordners, nicht auf dem echten Server. Der Updater sichert die Welt nicht.

## 1. Speicherort wählen und Modpack exportieren

Der Speicherort ist der Platz, von dem Spieler und Minecraft-Server das Modpack laden. Du hast zwei gleichwertige Möglichkeiten:

| | A: GitHub | B: Eigener Server |
|---|---|---|
| Du brauchst | ein GitHub-Konto | einen Webserver mit https und Domain |
| Neue Version | Release mit `.mrpack` anlegen | `.mrpack` in der App wählen |
| Unterschrift | keine, geschützt durch dein GitHub-Konto | jede Version ist mit deinem Admin-Schlüssel unterschrieben |

Das Modpack bereitest du in beiden Fällen gleich vor:

1. In der Instanz den Server in die Serverliste eintragen. Diese Adresse bekommen alle Spieler. Steht dort nur ein Server, ist es der richtige, sonst zählt der oberste. Läuft er nicht auf Port 25565, gehört der Port dazu.
2. Instanz als **Modrinth-Pack (`.mrpack`)** exportieren. Anhaken: `mods`, `config`, `servers.dat` und was sonst zum Modpack gehört, zum Beispiel `kubejs`.

Alles im Modpack ist für jeden lesbar, auch Configs und die Serveradresse. **Sieh die Configs vorher auf Passwörter und Tokens durch, das prüft hier niemand für dich.**

### Möglichkeit A: GitHub

1. Auf GitHub ein neues, **öffentliches** Repo anlegen, zum Beispiel `psychose-pack`.
2. Im Repo auf „Releases“, „Create a new release“: Version als Tag eintragen (zum Beispiel `v4.0-alpha`), die `.mrpack`-Datei anhängen, im Text die Änderungen beschreiben, veröffentlichen.

### Möglichkeit B: Eigener Server

Der Webserver kann ein völlig separater sein, zum Beispiel ein Webspace, ein NAS oder ein kleiner VPS. Er muss **nicht** der Minecraft-Server sein. Wichtig ist:

- Er ist **von außen** über https erreichbar, denn alle Spieler und der Minecraft-Server laden dort.
- Leitet dein Tunnel nur den Minecraft-Port weiter, braucht der Download einen zweiten Weg, zum Beispiel eine weitere Freigabe oder einen Webspace woanders.

Es gibt zwei Arten, ihn zu füllen:

- **„Eigener Server“:** Dort läuft `psychose serve` hinter Caddy oder nginx. Die App lädt direkt hoch.
- **„Ordner / SFTP“:** Ein gewöhnlicher Webspace reicht. Die App schreibt in einen Ordner auf deinem PC, den lädst du selbst hoch.

Wie man beides einrichtet, steht mit fertigen Beispielen in [Speicherort einrichten](speicherort.md). Veröffentlicht wird in Schritt 2.

## 2. App als Admin einrichten

1. App öffnen, **Strg+Umschalt+A** drücken und einen Code mit mindestens 8 Zeichen festlegen.
2. Unter „Speicherort“ deine Möglichkeit wählen:
   - **A, „GitHub“:** Bei „Adresse“ dein Repo eintragen, zum Beispiel `deinname/psychose-pack`, und speichern. Ein GitHub-Token ist nicht nötig.
   - **B, „Eigener Server“:** Bei „Adresse“ zum Beispiel `https://pack.example.de` eintragen, bei „Zugangstoken“ den Token deines Servers, und speichern.
   - **B, „Ordner / SFTP“:** Bei „Öffentliche Adresse“ die https-Adresse eintragen, mit „Ordner wählen“ den Ordner aussuchen, in den die App schreiben soll, und speichern.
3. Nur bei „Eigener Server“: `psychose serve` braucht deinen öffentlichen Schlüssel. Er ist der Teil hinter dem `#` in der langen Einladung. Den Server damit starten, dann in der App „Verbindung testen“ (vorher speichern).
4. Nur bei B: Unter „Veröffentlichen“ die Art „.mrpack-Datei“ nehmen, mit „.mrpack-Datei wählen“ deine Datei aussuchen, Version und Änderungen ansehen und auf „Veröffentlichen“ klicken. Bei „Ordner / SFTP“ danach den Inhalt des Ordners hochladen, `latest.json` zuletzt.
5. Die **lange Einladung** kopieren und an die Spieler schicken. Sie fügen sie einmal in die App ein.
6. Die Schlüsseldatei sichern (ganz unten unter „Speicherort“). Ohne sie und deinen Code kannst du Feedback nicht mehr lesen und auf dem eigenen Server nichts mehr veröffentlichen.

**Kurzer Einladungscode (später):** „Erzeugen“ macht einen kurzen Code und die verschlüsselte Datei `psychose-config.txt`. Der Code funktioniert nur in Apps, die diese Datei kennen. Schick die Datei an die Person, die die App baut, dann ist sie in der nächsten Version fest eingebaut. Zum Ausprobieren kannst du sie auch neben das Programm legen.

## 3. Minecraft-Server

1. Paket entpacken, zum Beispiel neben den Serverordner. NeoForge muss schon installiert sein, das Programm nennt nur die nötige Version.
2. Den „Befehl für den Minecraft-Server“ aus der App kopieren und den Pfad anpassen. Er gehört ins Startskript, vor den eigentlichen Start:

```bash
./psychose update --side server --dir /pfad/zum/server --einladung 'EINLADUNG' || echo "Update nicht möglich, starte mit der alten Version"
```

3. Server starten. Im Log steht: „Feedback und Fehlerberichte kommen auf dem Minecraft-Port an“.

Der Befehl erneuert zuerst sich selbst, wenn es eine neue Version des Programms gibt. Er sucht auf GitHub und auf deinem eigenen Server, die neuere gewinnt. Er tauscht sich nur aus, wenn Prüfsumme und Start klappen, sonst läuft die alte Version weiter. Abschalten geht mit `--no-self-update`. Danach holt er die Mods für den Server und legt die kleine Mod `psychose-server.jar` dazu. Sie nimmt Feedback an und nennt den Apps die Version des Servers. Das läuft über den normalen Minecraft-Port, dafür braucht der Tunnel **keine weitere Freigabe**. Der Minecraft-Server selbst muss aber den Speicherort (GitHub oder deinen Server) und Modrinth erreichen können.

## 4. Bitte testen

| Nr. | Was | So sollte es sein |
|---|---|---|
| 1 | Einladung in der App einfügen, Launcher wählen | Modpack wird installiert, der Server steht in der Serverliste |
| 2 | Übersicht in der App | Server ist online, mit Spielerzahl |
| 3 | Aus dem Launcher spielen und auf den Server gehen | Klappt ohne weitere Handgriffe |
| 4 | Einstellungen, „Feedback geben“ | „Feedback gesendet“, **auch über den Tunnel** |
| 5 | Admin-Bereich, „Berichte“ | Die Nachricht ist da und lesbar |
| 6 | Taste und eine Config ändern, dann eine neue Version veröffentlichen | Die App aktualisiert von selbst, deine Änderungen bleiben |
| 7 | Server neu starten | Er holt sich dieselbe Version |
| 8 | Eigene Client-Mod hinzufügen, dann Update | Die Mod bleibt |
| 9 | Neue Version veröffentlichen, aber den Server noch nicht neu starten | Die App weist auf unterschiedliche Versionen hin, das Spiel startet trotzdem |

**Zurückmelden:** Nummer, was passiert ist, Windows oder Linux, welcher Launcher. Bei Fehlern in der App „Fehler melden“ benutzen oder die angebotene Datei schicken, beim Server die Ausgabe des Befehls und `logs/latest.log`.

Noch nie ausprobiert und deshalb besonders interessant: die App unter Windows, echte Launcher, echtes GitHub, ein eigener Webserver im Internet und euer echter Tunnel.

## 5. Neue Version herausgeben

Zuerst wie in Schritt 1 als `.mrpack` exportieren. Dann:

- **A, GitHub:** Release mit der `.mrpack`-Datei anlegen, fertig. Es zählt immer das **neueste** Release mit so einer Datei, auch Alpha und Beta. Entwürfe zählen nicht.
- **B, eigener Server:** In der App unter „Veröffentlichen“ die neue `.mrpack`-Datei wählen und veröffentlichen. Die Version kommt aus dem Modpack. Ist sie leer oder schon vergeben, schlägt die App die nächste vor. Bei „Ordner / SFTP“ danach wieder hochladen.

Die Apps prüfen alle 30 Minuten und vor jedem Spielstart, der Server bei jedem Neustart.

- **Etwas ist kaputt?** Auf GitHub das Release löschen, dann gilt wieder das vorherige. Auf dem eigenen Server die ältere `.mrpack`-Datei unter einer **neuen** Versionsnummer noch einmal veröffentlichen.
- **Entfernte Mods** verschwinden auch bei Spielern und Server. Bei Mods für die Weltgenerierung vorher ein Backup machen.
- **Nur Client oder nur Server:** Bei Mods von Modrinth erkennt das Programm es selbst.
- **Feineres** wie Neustartzeiten, Kategorien oder optionale Mods steht freiwillig in `config/psychose-regeln.toml`, siehe Beispiel im Server-Paket.

Auf dem eigenen Server kann die App statt einer `.mrpack` auch direkt „Aus einer Instanz“ veröffentlichen.

## Neue Versionen des Updaters

Kommen von selbst. App und Server-Programm schauen in die Releases des Updaters auf GitHub und auf deinen eigenen Server. Die neuere Version gewinnt. Ist eine der beiden Stellen nicht erreichbar, reicht die andere. Die App prüft alle 30 Minuten und installiert, sobald das Fenster zu ist. Beim `.deb` klickt man auf „Jetzt installieren“ und gibt das Passwort ein. Der Server prüft bei jedem Neustart.

Soll dein eigener Server die Versionen auch anbieten, klick unter „Speicherort“ bei „App für die Spieler“ auf „Von GitHub übernehmen“. Das kopiert die neueste App und das neueste Server-Programm, unterschrieben mit deinem Schlüssel. Nach einer neuen Version des Updaters klickst du wieder darauf. Eigene Pakete verteilst du mit „Dateien wählen“.

## Sicherheit

- **Mods sind Programme.** Kein Updater erkennt sicher, ob eine Mod schädlich ist. Nimm nur Mods aus Quellen, denen du vertraust. Die App zeigt an, welche Mods nicht bei Modrinth veröffentlicht sind.
- Abgelehnt werden: Programme und Skripte wie `.exe`, `.bat` oder `.sh`, Mods aus anderen Quellen als Modrinth, CurseForge, GitHub und GitLab, unbekannte Mod-Dateien mit versteckten Programmen, veränderte Downloads und Dateien des Servers wie `server.properties`. Welten, Tasten und `options.txt` im Modpack werden übergangen.
- **Bei GitHub:** Wer ins Pack-Repo schreiben darf, verteilt Mods an alle. Schalte die Zwei-Faktor-Anmeldung ein und gib niemandem unnötig Zugriff.
- **Bei eigenem Server:** Jede Version ist mit deinem Admin-Schlüssel unterschrieben. Wer in den Webserver einbricht, kann deshalb keine fremden Mods verteilen, höchstens Updates verhindern. Die Schlüsseldatei und dein Code gehören **nicht** auf den Webserver. Heb eine Sicherung an einem sicheren Ort auf. Das Modpack bleibt für jeden lesbar, der die Adresse kennt.
- Wie für das Pack-Repo gilt das auch für das Repo des Updaters: Von dort erneuern sich App und Server-Programm.
- Der Einladungscode gilt für alle und lässt sich weitergeben. Er versteckt nur, wo das Modpack liegt. Einzelne Personen sperrst du mit der Whitelist aus, die solltest du ohnehin einschalten.
- Feedback ist auf 2000 Zeichen begrenzt und wird nur als Text angezeigt. Es ist für dich verschlüsselt, auch der Server kann es nicht lesen. Der Server nimmt höchstens 40 Nachrichten pro Stunde an und bewahrt 200 auf. Lösche also erledigte.

## Wenn etwas klemmt

| Meldung | Ursache |
|---|---|
| „Es gibt noch kein Release mit einer .mrpack-Datei“ | Release ist ein Entwurf, oder die Datei fehlt |
| „… antwortet mit Fehler 404“ oder „… gibt es nicht (404)“ | GitHub: Das Pack-Repo ist privat oder falsch geschrieben. Eigener Server: falsche Adresse oder noch nichts veröffentlicht |
| „… antwortet mit Fehler 403“ oder 429 | GitHub erlaubt 60 Abfragen pro Stunde je Internetanschluss. Später geht es wieder, gespielt werden kann trotzdem |
| „… ist nicht erreichbar“ | Der Server ist aus, von außen nicht freigegeben, oder das Zertifikat stimmt nicht |
| „Nur https-Adressen sind erlaubt“ | Die Adresse beginnt mit `http://` |
| „Der Server lehnt den Zugang ab“ | Der „Zugangstoken“ in der App ist nicht der Token von `psychose serve` |
| „… hochladen: Fehler 413“ | nginx erlaubt nur kleine Dateien, `client_max_body_size 512m` setzen |
| „… kommt nicht von Modrinth, CurseForge, GitHub oder GitLab“ | Die Mod-Datei beim Export selbst ins Modpack legen |
| „Der Server kennt deinen Admin-Schlüssel nicht“ | Im Startbefehl steht eine alte Einladung, oder der Server wurde seitdem nicht neu gestartet |
| Feedback wird nur als Datei angeboten | Der Server ist aus, `psychose-server.jar` fehlt, oder im Tunnel steckt ein Proxy wie Velocity oder BungeeCord. Ein reiner TCP-Tunnel ist in Ordnung |
| Server wird als „nicht erreichbar“ angezeigt | Der Port fehlt in der Adresse. SRV-Einträge der Domain löst die App nicht auf |

## Weitere Möglichkeiten

Webserver einrichten, zwischen GitHub und eigenem Server wechseln, Befehle statt App: siehe [Speicherort einrichten](speicherort.md).
