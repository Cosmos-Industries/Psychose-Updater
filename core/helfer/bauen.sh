#!/bin/sh
# Baut assets/psychose-start.jar. Braucht ein JDK ab 21. Aufruf: helfer/bauen.sh [Zieldatei]
set -eu
cd "$(dirname "$0")"
to=$(realpath -m "${1:-../assets/psychose-start.jar}")
tmp=$(mktemp -d)
trap 'rm -r "$tmp"' EXIT
javac --release 21 -encoding UTF-8 -g:none -d "$tmp/alles" $(find . -name '*.java')
mkdir -p "$tmp/jar/META-INF/services"
cp -r "$tmp/alles/io" "$tmp/jar/"
echo io.github.cosmosindustries.psychose.Start > "$tmp/jar/META-INF/services/net.neoforged.neoforgespi.earlywindow.GraphicsBootstrapper"
# Fester Wert und keine Komprimierung, damit jedes JDK 21 genau dieselbe Datei baut
printf 'Created-By: Psychose\nAutomatic-Module-Name: io.github.cosmosindustries.psychose\n' > "$tmp/manifest"
rm -f "$to"
jar --create --no-compress --date=2026-01-01T00:00:00Z --file "$to" --manifest "$tmp/manifest" -C "$tmp/jar" .
