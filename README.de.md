<div align="center">

<img src="assets/logo/logo.svg" width="112" alt="Logo von Touchstone CI">

<h1>Touchstone CI</h1>

Testet jeden neuen Commit auf Ihrem Rechner, in einem Docker-Container ohne Netzwerk und mit engen Grenzen.

[Website (Englisch)](https://touchstone-ci.nafru.com/en/) | [Download](https://github.com/0furkancolak/touchstone-ci/releases/latest) | [Sponsor](https://github.com/sponsors/nafrucom)

[English](README.md) | [Türkçe](README.tr.md) | Deutsch

[![Neueste Version](https://img.shields.io/github/v/release/0furkancolak/touchstone-ci?label=Version)](https://github.com/0furkancolak/touchstone-ci/releases/latest)
[![Status der CI](https://github.com/0furkancolak/touchstone-ci/actions/workflows/ci.yml/badge.svg)](https://github.com/0furkancolak/touchstone-ci/actions/workflows/ci.yml)
[![Lizenz: Apache-2.0](https://img.shields.io/badge/Lizenz-Apache--2.0-blue)](LICENSE)

</div>

![Terminal: touchstone-ci list zeigt drei Commits, einer gescheitert, zwei bestanden, log zeigt den gescheiterten Schritt mit seiner Meldung, stats die Erfolgsquote jedes Schritts](docs/ekran.png)

## Bei mir lief es

Wenn Sie Tests im eigenen Ordner ausführen, fließt alles in das Ergebnis ein: eine vergessene Datei, ein auf Ihrem Rechner installiertes Paket, ein noch laufender Dienst. Ob der Commit für sich allein funktioniert, sagt meist erst die entfernte CI, nach dem Push.

Touchstone CI holt diese Prüfung auf Ihren Rechner. Es nimmt nur, was im Commit steckt, entpackt es in einem Container und führt dort Ihre Schritte aus. Arbeitsverzeichnis, Index und Branches bleiben, wie sie sind. Sie arbeiten weiter, und jeder Commit bekommt ein Ergebnis und ein Log.

## Funktionen

- **Beobachtet Ihre Branches.** Commits, die während einer Pause entstanden sind, werden beim nächsten Start getestet.
- **Enge Grenzen von Anfang an.** Kein Netzwerk, keine Capabilities, 1024 MB Speicher, eine CPU, 256 Prozesse und 600 Sekunden pro Schritt. Netzwerk und Grenzen lassen sich ändern.
- **Mehrere Versionen, eine Datei.** Dieselben Schritte können in `python:3.12` und `python:3.13` laufen.
- **Bedingungen und Artefakte.** Schritte laufen immer, nur nach einem Fehler oder nur, wenn sich bestimmte Dateien geändert haben. Berichte und andere Dateien lassen sich aufbewahren.
- **Ein Commit kann seine Grenzen nicht lockern.** Die Schrittdatei wird beim Start aus Ihrem Arbeitsverzeichnis gelesen. Einstellungen, die Ihren Rechner betreffen, stehen in einer eigenen Datei, die kein Commit ändern kann.
- **Zeigt unzuverlässige Schritte.** `stats` nennt Laufzeiten und Schritte, die beim selben Commit mal bestanden haben und mal nicht.
- **Räumt hinter sich auf.** Container werden nach Erfolg, Fehler, Zeitüberschreitung und Ctrl-C entfernt, und zwar nur die eigenen.
- **Passt in Skripte.** Eindeutige Exit-Codes, `list --json`, ein HTML-Bericht und ein Benachrichtigungsbefehl.

## Installation

Sie brauchen git 2.31 oder neuer, den Befehl `docker` und ein laufendes Docker. Unter Windows muss Docker Linux-Container ausführen.

### macOS und Linux

Mit [Homebrew](https://brew.sh). Das Mac-Paket läuft auf Apple Silicon und Intel.

```sh
brew install 0furkancolak/tap/touchstone-ci
```

### Windows

Mit [Scoop](https://scoop.sh):

```powershell
scoop bucket add 0furkancolak https://github.com/0furkancolak/scoop-bucket
scoop install touchstone-ci
```

### Installationsdateien

Auf [der Seite der neuesten Version](https://github.com/0furkancolak/touchstone-ci/releases/latest) liegen `-setup.exe` für Windows, `.deb` für Debian und Ubuntu und ein `.tar.gz` für andere Linux-Systeme. Das Mac-Paket ist signiert und von Apple freigegeben. Die Windows-Datei ist nicht signiert, deshalb warnt Windows beim Öffnen.

### Aus dem Quellcode

Mit Rust 1.89 oder neuer:

```sh
git clone https://github.com/0furkancolak/touchstone-ci
cd touchstone-ci
cargo install --locked --path .
```

## Schnellstart

`touchstone-ci init` schreibt eine erste `touchstone-ci.toml`, die zu Ihrem Projekt passt. Sie kann so aussehen:

```toml
image = "alpine:3.20"

[[steps]]
name = "lint"
run = "sh -n test.sh"

[[steps]]
name = "test"
run = "sh ./test.sh"
```

Danach im selben Verzeichnis:

```sh
touchstone-ci check          # prüft die Datei, ohne etwas auszuführen
touchstone-ci run --follow   # testet HEAD sofort und zeigt die Ausgabe
touchstone-ci watch --tui    # wartet auf Commits, mit Live-Bildschirm
touchstone-ci list           # bisherige Ergebnisse
touchstone-ci log HEAD~1     # das Log eines Commits
touchstone-ci rerun          # testet nicht bestandene Commits erneut
```

Exit-Codes von `run`: 0 (bestanden), 1 (gescheitert oder Zeit überschritten), 2 (nicht testbar), 130 (abgebrochen).

## Grenzen

- **Docker isoliert schwächer als eine virtuelle Maschine.** Verlassen Sie sich bei bösartigem Code nicht allein darauf.
- Der Benachrichtigungsbefehl in `.git/touchstone-ci/local.toml` läuft auf Ihrem eigenen Rechner, außerhalb des Containers.
- **Unter Windows wurde es nie mit einem echten Docker getestet**, und niemand hat es dort von Hand benutzt. Die Tests laufen dort mit einem Ersatz für `docker`.
- **Unter macOS wurde es nur mit OrbStack getestet.** Docker Desktop, Colima und ein echter Intel-Mac wurden nicht getestet. Unter Linux lief es mit Docker 29.
- Tests, die Abhängigkeiten herunterladen, brauchen ein Image, das sie enthält, einen schreibgeschützten Cache oder `network = "bridge"`.
- Ohne `disk_mb` ist die Nutzung der Festplatte unbegrenzt. Gemessen wird einmal pro Sekunde, ein schneller Schritt kann die Grenze also kurz überschreiten.
- Pro Repository läuft nur ein `watch`, `run` oder `rerun` gleichzeitig. `--jobs` startet darin mehrere Container.
- GitHub-Actions-Dateien führt es nicht aus. Schritte sind einfache Shell-Befehle.

[Alle Grenzen](docs/usage.md#limits) (auf Englisch)

## Dokumentation

- [Ausführliche Referenz](docs/usage.md) (auf Englisch): alle Befehle und Optionen, alle Einstellungen, Exit-Codes, die Arbeitsweise und alle Grenzen
- [Änderungen](CHANGELOG.md) (auf Englisch)

## Mitmachen

Fehler und Ideen sind in [den Issues](https://github.com/0furkancolak/touchstone-ci/issues) willkommen. `cargo test` führt die Tests aus. Sicherheitsprobleme gehören nicht in ein öffentliches Issue. [SECURITY.md](SECURITY.md) beschreibt die private Meldung.

## Unterstützung

Wenn Ihnen Touchstone CI nützt, können Sie das Projekt über [GitHub Sponsors](https://github.com/sponsors/nafrucom) unterstützen. Alle Funktionen bleiben in jedem Fall kostenlos. Für alles andere gibt es [die Kontaktseite von Nafru](https://nafru.com/de/kontakt).

## Lizenz

[Apache-2.0](LICENSE). Die Lizenzen der enthaltenen Software stehen in [THIRD_PARTY_LICENSES.txt](THIRD_PARTY_LICENSES.txt).
