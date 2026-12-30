#!/bin/bash
# Sucht in allen Commits nach Zugangsdaten, mit --neu nur in dem, was gerade eingecheckt wird.
# Zeigt nur den Fundort, nie den Inhalt.
set -euo pipefail
cd "$(dirname "$0")/.."
muster='gh[pousr]_[A-Za-z0-9]{30,}|github_pat_[A-Za-z0-9_]{30,}|-----BEGIN [A-Z ]*PRIVATE KEY|discord(app)?\.com/api/webhooks/[0-9]{5,}|AKIA[0-9A-Z]{16}|xox[abpr]-[0-9A-Za-z-]{10,}|eyJ[A-Za-z0-9_-]{20,}\.eyJ|"secret": *"[A-Za-z0-9+/=]{40,}"'
namen='(^|/)(\.env(\..*)?|[^/]*\.(key|key\.json|pem|p12|pfx)|zugang\.txt|discord\.txt)$'
fund=0
if [ "${1:-}" = --neu ]; then
  if treffer=$(git grep --cached -lIE "$muster" --); then echo "Zugangsdaten in: $treffer"; fund=1; fi
  if treffer=$(git ls-files --cached | grep -E "$namen"); then echo "Geheime Datei: $treffer"; fund=1; fi
  [ $fund = 0 ] || { echo "Nichts wurde eingecheckt. Nimm die Zugangsdaten heraus und versuche es noch einmal."; exit 1; }
  exit 0
fi
while read -r c; do
  if treffer=$(git grep -lIE "$muster" "$c" --); then echo "Zugangsdaten in: $treffer"; fund=1; fi
done < <(git rev-list --all)
if treffer=$(git log --all --name-only --format= | sort -u | grep -E "$namen"); then echo "Geheime Datei eingecheckt: $treffer"; fund=1; fi
[ $fund = 0 ] && echo "Keine Zugangsdaten gefunden" || { echo "Bitte den Zugang sofort sperren und neu anlegen, Löschen allein reicht nicht."; exit 1; }
