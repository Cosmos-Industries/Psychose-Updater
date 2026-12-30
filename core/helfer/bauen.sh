#!/bin/sh
# Baut die beiden kleinen Java-Dateien. Braucht ein JDK ab 21. Aufruf: helfer/bauen.sh [Zielordner]
# psychose-start.jar: Starthilfe für die Spieler. psychose-server.jar: nimmt Feedback über den Minecraft-Port an.
set -eu
cd "$(dirname "$0")"
to=$(realpath -m "${1:-../assets}")
tmp=$(mktemp -d)
trap 'rm -r "$tmp"' EXIT
mkdir -p "$to" "$tmp/start/META-INF/services" "$tmp/server/META-INF"
for m in start server; do
  javac -nowarn --release 21 -encoding UTF-8 -g:none -d "$tmp/$m-alles" $(find $m -name '*.java')
  mkdir -p "$tmp/$m/io"
  cp -r "$tmp/$m-alles/io/github" "$tmp/$m/io/"
done
echo io.github.cosmosindustries.psychose.Start > "$tmp/start/META-INF/services/net.neoforged.neoforgespi.earlywindow.GraphicsBootstrapper"
cp server/META-INF/neoforge.mods.toml "$tmp/server/META-INF/"
# Fester Wert und keine Komprimierung, damit jedes JDK 21 genau dieselbe Datei baut
printf 'Created-By: Psychose\nAutomatic-Module-Name: io.github.cosmosindustries.psychose\n' > "$tmp/start.mf"
printf 'Created-By: Psychose\n' > "$tmp/server.mf"
for m in start server; do
  rm -f "$to/psychose-$m.jar"
  jar --create --no-compress --date=2026-01-01T00:00:00Z --file "$to/psychose-$m.jar" --manifest "$tmp/$m.mf" -C "$tmp/$m" .
done
