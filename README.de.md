<div align="center">

<img src="assets/logo/logo.svg" width="112" alt="">

<h1>Ripple Watch</h1>

Führt Ihren Befehl bei Dateiänderungen neu aus und beendet vorher alle Prozesse, die der letzte Lauf zurückgelassen hat.

[Website (Englisch)](https://ripple-watch.nafru.com/en/) | [Download](https://github.com/0furkancolak/ripple-watch/releases/latest) | [Sponsern](https://github.com/sponsors/nafrucom)

[English](README.md) | [Türkçe](README.tr.md) | Deutsch

[![Version](https://img.shields.io/github/v/release/0furkancolak/ripple-watch)](https://github.com/0furkancolak/ripple-watch/releases/latest)
[![CI](https://github.com/0furkancolak/ripple-watch/actions/workflows/ci.yml/badge.svg)](https://github.com/0furkancolak/ripple-watch/actions/workflows/ci.yml)
[![Lizenz](https://img.shields.io/badge/Lizenz-Apache--2.0-blue)](LICENSE)

</div>

![Ripple Watch startet ein Python-Skript, bemerkt eine geänderte Datei, startet das Skript erneut und fasst beide Läufe zusammen](docs/ekran.png)

## Warum

Speichern, ins Terminal wechseln, Pfeil nach oben, Enter, und das den ganzen Tag. Ein Watcher nimmt Ihnen das ab. Startet der Befehl aber einen Server, kann der alte Prozess übrig bleiben, und der Port ist belegt. Schreibt der Befehl in eine beobachtete Datei, entsteht sogar eine Endlosschleife.

Ripple Watch beendet vor jedem Lauf die gesamte Prozessgruppe des vorigen samt Unterprozessen. Es bemerkt auch einen Befehl, der sich selbst auslöst, nennt die Datei und bremst.

## Funktionen

- **Macht den Port frei.** Der alte Server und seine Unterprozesse sind beendet, bevor der neue startet.
- **Beachtet `.gitignore`.** Build-Ausgaben und temporäre Dateien von Editoren lösen keinen Lauf aus. `--explain` sagt, warum ein Pfad beobachtet wird oder nicht.
- **Fasst Änderungen zusammen.** Mehrmaliges Speichern hintereinander führt zu einem Lauf.
- **Übergibt die geänderten Dateien.** `{path}` setzt jede Datei als eigenes Argument in den Befehl ein, ohne Shell dazwischen.
- **Mehrere Regeln in einer Datei.** Tests, Dokumentation und ein Server laufen über `ripple-watch.toml` nebeneinander oder in fester Reihenfolge.
- **Sie bestimmen, was während eines Laufs passiert.** Eine Änderung startet den Befehl neu, wartet auf sein Ende oder wird ignoriert. `--reload-signal` fordert einen Server stattdessen zum Neuladen auf.
- **Reagiert auf das Ergebnis.** Befehle nach Erfolg oder Fehler, ein Zeitlimit, Ausgabe nur bei Fehlern und Ereignisse als JSON-Zeilen.

## Installation

**macOS und Linux** mit [Homebrew](https://brew.sh):

```sh
brew install 0furkancolak/tap/ripple-watch
```

**Windows** mit [Scoop](https://scoop.sh):

```powershell
scoop bucket add 0furkancolak https://github.com/0furkancolak/scoop-bucket
scoop install ripple-watch
```

**Installationsprogramme und Archive** finden Sie auf [der Seite der neuesten Version](https://github.com/0furkancolak/ripple-watch/releases/latest):

| System | Datei |
| --- | --- |
| Windows (x86_64) | `-setup.exe`, installiert nur für Ihr Benutzerkonto und trägt das Programm in `PATH` ein |
| Debian und Ubuntu (x86_64) | `.deb` |
| Andere Linux-Systeme (x86_64, glibc 2.35 oder neuer) | `.tar.gz` |

Das Mac-Paket ist signiert und von Apple beglaubigt. Die Windows-Dateien sind nicht signiert, deshalb warnt Windows, wenn Sie eine von Hand heruntergeladene Datei öffnen. Ob ein Download unbeschädigt ist, können Sie mit der Datei `SHA256SUMS` auf derselben Seite prüfen.

**Aus dem Quellcode** mit Rust 1.91 oder neuer:

```sh
git clone https://github.com/0furkancolak/ripple-watch
cd ripple-watch
cargo install --locked --path .
```

## Schnellstart

```sh
ripple-watch cargo test                          # bei jeder Änderung die Tests ausführen
ripple-watch -w src -- cargo run                 # nur src beobachten und das Programm neu starten
ripple-watch --exts rs -- rustfmt {path}         # nur die geänderte Datei formatieren
ripple-watch -- sh -c 'make && ./app'            # && und | über eine Shell verwenden
ripple-watch --explain target/debug              # warum wird dieser Pfad nicht beobachtet?
ripple-watch init                                # eine erste ripple-watch.toml schreiben
```

`ripple-watch run` startet alle Regeln dieser Datei, `ripple-watch check` sucht darin nach Fehlern. So sieht eine Regel aus:

```toml
[[rule]]
name = "test"
watch = ["src", "tests"]
exts = ["rs"]
command = ["cargo", "test"]
```

Im Terminal genügt eine einzelne Taste:

| Taste | Wirkung |
| --- | --- |
| Enter | Führt den Befehl sofort neu aus |
| `p` | Hält an, ein zweiter Druck setzt fort |
| `s` | Fasst die letzten Läufe zusammen |
| `c` | Leert das Terminal |
| `q` | Beendet den Befehl und das Programm |

## Grenzen

- **Unter Windows kann ein geänderter Dateiname als Code gelten.** `cmd` setzt `%RIPPLE_WATCH_CHANGED_PATHS%` in den Text des Befehls ein. Eine Datei mit `&` im Namen könnte so etwas ausführen. `{path}` als Argument ist sicher.
- Programme, die ihre Argumente als Code verstehen, etwa `ssh`, `eval` oder `find -exec`, sind mit `{path}` auf keinem System sicher.
- Der Befehl erhält keine Eingaben von der Tastatur.
- Unter macOS und Linux lassen sich Prozesse nicht beenden, die etwa mit `setsid` in eine andere Gruppe wechseln.
- Schleifen werden anhand des zeitlichen Ablaufs vermutet. Bei einem Befehl mit stark schwankender Dauer bleiben sie unter Umständen unbemerkt.
- Symbolischen Links auf Verzeichnisse wird nicht gefolgt. Deren Ziel können Sie mit `-w` angeben.
- Eine geänderte `ripple-watch.toml` gilt erst nach einem Neustart.
- Ob eine Meldung von `--notify` wirklich auf dem Bildschirm erscheint, hat noch niemand überprüft, und `--poll` wurde nicht auf einem echten Netzlaufwerk ausprobiert.
- **Unter Windows hat es noch niemand von Hand benutzt.** Die Tests laufen dort auf einem Rechner von GitHub mit Windows Server 2022. Der Intel-Teil des Mac-Pakets wurde nur mit Rosetta gestartet, nie auf einem echten Intel-Mac benutzt.

Netzlaufwerke, sehr große Verzeichnisbäume und die Lücken unter Windows behandelt die [vollständige Liste](docs/usage.md#limits).

## Dokumentation

- [Referenz auf Englisch](docs/usage.md): alle Optionen, die Einstellungsdatei, Tasten, geänderte Pfade, Hooks, Windows, Exit-Codes, die Funktionsweise und sämtliche Grenzen. Eine deutsche Fassung gibt es nicht.
- [Änderungen](CHANGELOG.md) (Englisch)
- [Sicherheit](SECURITY.md) (Englisch)

## Mitmachen

Fehler und Ideen können Sie als [Issue](https://github.com/0furkancolak/ripple-watch/issues) melden. Bevor Sie eine Änderung einreichen, sollten `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` und `cargo test --locked` fehlerfrei durchlaufen. Sicherheitslücken gehören nicht in ein öffentliches Issue. Wie Sie sie vertraulich melden, steht in [SECURITY.md](SECURITY.md).

## Unterstützen

Ripple Watch ist kostenlos. Wenn Ihnen das Programm hilft, können Sie die Arbeit über [GitHub Sponsors](https://github.com/sponsors/nafrucom) unterstützen. Alle Funktionen bleiben in jedem Fall kostenlos.

## Lizenz

[Apache-2.0](LICENSE). Die Lizenzen der enthaltenen Bibliotheken stehen in [THIRD_PARTY_LICENSES.txt](THIRD_PARTY_LICENSES.txt).

Entwickelt von [Nafru](https://nafru.com). Für alles andere gibt es die [Kontaktseite](https://nafru.com/de/kontakt).
