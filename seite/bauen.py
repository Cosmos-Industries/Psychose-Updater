"""Baut die Webseite: python3 seite/bauen.py ZIELORDNER (braucht das Paket markdown).
Doku und Changelog entstehen aus docs/, damit es sie nur einmal gibt. ui/ kommt als Vorschau mit Beispieldaten dazu."""
import html, pathlib, posixpath, re, shutil, sys
import markdown

HIER = pathlib.Path(__file__).parent
WURZEL = HIER.parent
REPO = "Cosmos-Industries/Psychose-Updater"
DOKU = {"de": {"doku.html": "spieler.md", "doku-server.html": "server-admin.md", "doku-speicherort.html": "speicherort.md"},
        "en": {"doku.html": "en/players.md", "doku-server.html": "en/server-admin.md", "doku-speicherort.html": "en/storage.md"}}
AENDERUNGEN = {"de": "aenderungen.md", "en": "en/changelog.md"}
TEXTE = {
    "de": {"inhalt": "Zum Inhalt", "menue": "Hauptmenü", "doku": "Doku", "versionen": "Versionen", "andere": "English",
           "spieler": "Für Spieler", "server": "Für den Server", "speicherort": "Speicherort", "aenderungen": "Änderungen", "quelltext": "Quelltext", "hier": "Auf dieser Seite",
           "titel": "Doku zum Psychose Updater", "text": "Anleitung zum Psychose Updater",
           "reiter": ("Spieler", "Server", "Speicherort"), "neues": "Was sich in App und Server-Programm geändert hat.", "laden": "Zum Herunterladen",
           "fuss": "Von uns für unseren Server gebaut. Das hier ist kein offizielles Minecraft-Produkt und hat nichts mit Mojang oder Microsoft zu tun."},
    "en": {"inhalt": "Skip to content", "menue": "Main menu", "doku": "Docs", "versionen": "Versions", "andere": "Deutsch",
           "spieler": "For players", "server": "For the server", "speicherort": "Storage", "aenderungen": "Changelog", "quelltext": "Source code", "hier": "On this page",
           "titel": "Psychose Updater docs", "text": "Guide to the Psychose Updater",
           "reiter": ("Players", "Server", "Storage"), "neues": "What changed in the app and the server program.", "laden": "Go to downloads",
           "fuss": "Built by us for our server. This isn’t an official Minecraft product and has nothing to do with Mojang or Microsoft."},
}


def bild(m):
    name, alt = m[1], html.escape(m[2])
    return (f'<figure><picture><source media="(prefers-color-scheme:dark)" srcset="{{{{w}}}}bilder/{name}-dark.webp">'
            f'<img src="{{{{w}}}}bilder/{name}-light.webp" width="2080" height="1400" alt="{alt}" draggable="false"></picture></figure>')


def seite(ziel, sprache, name, titel, text, inhalt):
    s = (HIER / "rahmen.html").read_text("utf-8")
    aktiv = ' aria-current="page"'
    pfad = "" if name == "index.html" else name
    en = sprache == "en"
    werte = {f"t:{k}": v for k, v in TEXTE[sprache].items()} | {"sprache": sprache, "andere-sprache": "de" if en else "en",
             "andere": ("../" if en else "en/") + pfad, "datei": pfad, "inhalt": inhalt, "w": "../" if en else "",
             "titel": html.escape(titel), "text": html.escape(text), "an-doku": aktiv if name in DOKU["de"] else "",
             "an-versionen": aktiv if name in ("versionen.html", "aenderungen.html") else "", "repo": REPO}
    for k, v in werte.items():
        if not isinstance(v, str):
            continue
        s = s.replace("{{%s}}" % k, v)
    assert "{{" not in s, f"Offener Platzhalter in {name}"
    (ziel / ("en" if en else "") / name).write_text(s, "utf-8")


def anker(wert, trenner):
    """Wie GitHub, damit dieselben Links dort und auf der Webseite gehen, auch mit Umlauten."""
    return re.sub(r"[^\w\- ]", "", wert.strip().lower()).replace(" ", trenner)


def verweise(inhalt, sprache, quelle):
    """Links zwischen den .md-Dateien zeigen auf die passende Seite, alles andere aus docs/ auf GitHub."""
    seiten = {datei: (s, name) for s, d in DOKU.items() for name, datei in d.items()}
    seiten |= {datei: (s, "aenderungen.html") for s, datei in AENDERUNGEN.items()}

    def neu(m):
        ziel, raute, stelle = m[1].partition("#")
        if not ziel or ":" in ziel:
            return m[0]
        datei = posixpath.normpath(posixpath.join("docs", posixpath.dirname(quelle), ziel))
        fund = seiten.get(datei.removeprefix("docs/"))
        if not fund:
            assert (WURZEL / datei).exists(), f"Toter Link in {quelle}: {m[1]}"
            return f'href="https://github.com/{REPO}/blob/main/{datei}{raute}{stelle}"'
        andere, name = fund
        vor = "" if andere == sprache else "../" if sprache == "en" else "en/"
        return f'href="{vor}{name}{raute}{stelle}"'

    return re.sub(r'href="([^"]*)"', neu, inhalt)


def lesen(sprache, quelle, slugify):
    md = markdown.Markdown(extensions=["tables", "fenced_code", "toc", "sane_lists"], extension_configs={"toc": {"toc_depth": "2-2", "slugify": slugify}})
    inhalt = md.convert((WURZEL / "docs" / quelle).read_text("utf-8"))
    inhalt = inhalt.replace("<table>", '<div class="table" tabindex="0"><table>').replace("</table>", "</table></div>")
    return verweise(inhalt, sprache, quelle), md.toc_tokens


def doku(sprache, name):
    t = TEXTE[sprache]
    inhalt, teile = lesen(sprache, DOKU[sprache][name], anker)
    reiter = "".join(f'<a href="{n}"{" aria-current=\"page\"" if n == name else ""}>{r}</a>' for n, r in zip(DOKU[sprache], t["reiter"]))
    punkte = "".join(f'<li><a href="#{p["id"]}">{p["name"]}</a></li>' for p in teile)
    return (f'<div class="wrap docs"><aside><div class="seg links">{reiter}</div><nav aria-label="{t["hier"]}"><ul id="toc">{punkte}</ul></nav></aside>'
            f'<article class="prose">{inhalt}</article></div>')


def aenderungen(sprache):
    # Feste Anker wie app-0-2-0, darauf zeigt die Seite „Versionen“
    inhalt, teile = lesen(sprache, AENDERUNGEN[sprache], lambda wert, _: re.sub(r"[ .]", "-", wert.lower()))
    falsch = [p["name"] for p in teile if not re.fullmatch(r"(App|Server) \d+\.\d+\.\d+", p["name"])]
    assert teile and not falsch, f"Überschriften in {AENDERUNGEN[sprache]} müssen „## App 1.2.3“ oder „## Server 1.2.3“ heißen: {falsch}"
    return f'<div class="wrap page"><article class="prose log">{inhalt}<p><a class="more" href="versionen.html">{TEXTE[sprache]["laden"]}</a></p></article></div>'


def main(ziel):
    (ziel / "en").mkdir(parents=True)
    shutil.copytree(HIER / "bilder", ziel / "bilder")
    shutil.copytree(WURZEL / "ui", ziel / "vorschau")
    shutil.copy(WURZEL / "app/icons/128x128.png", ziel / "icon.png")
    for f in ("style.css", "seite.js", "sprache.js"):
        shutil.copy(HIER / f, ziel)
    for sprache, t in TEXTE.items():
        for name in ("index.html", "versionen.html"):
            roh = (HIER / ("en" if sprache == "en" else "") / name).read_text("utf-8")
            kopf, inhalt = roh.split("-->\n", 1)
            titel, text = kopf.removeprefix("<!--").split("|")
            seite(ziel, sprache, name, titel, text, re.sub(r"\{\{bild (\w+)\|(.+?)\}\}", bild, inhalt))
        for name, wer in zip(DOKU[sprache], (t["spieler"], t["server"], t["speicherort"])):
            seite(ziel, sprache, name, f"{wer}: {t['titel']}", f"{t['text']}. {wer}.", doku(sprache, name))
        seite(ziel, sprache, "aenderungen.html", f"{t['aenderungen']}: Psychose Updater", t["neues"], aenderungen(sprache))


main(pathlib.Path(sys.argv[1]))
