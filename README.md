# DIM · Development Infrastructure Manager

Lokaler MVP für einen Betreiber mit vertrauenswürdigen Projektordnern. Die Beispielinstallation hat einen Windows-Rechner A (Hub und Quelle) und einen Debian-Rechner B (Ziel). Alle Rollen laufen als derselbe kompilierte Rust-Programmtyp. Der Hub integriert die Weboberfläche ohne Frontend-Build.

## Lokale Demo

Voraussetzungen sind Rust, Python 3, Git, Restic und Rclone im PATH. Zuerst cargo build --locked ausführen. Die Beta enthält ausschließlich Quellcode.

```powershell
python test.py --demo
```

Ein zufälliges temporäres Token mit mindestens 32 ASCII-Zeichen verdeckt eingeben. Die ausgegebene lokale URL öffnen und dasselbe Token verwenden. Die Demo erstellt zwei Agenten, Hub, Speicher und einen geprüften Snapshot in einem temporären Verzeichnis. Enter beendet die Demo und entfernt die Testdaten. Keine eigenen Dateien dort ablegen. Die Demo verwendet ein leeres GitHub-Konfigurationsverzeichnis.

## Installation

1. Rust stable mit Cargo und nativem C-Compiler installieren. Unter Windows die MSVC C++ Build Tools, unter Debian build-essential verwenden. SQLite wird mitgebaut. Pro Architektur im Projektverzeichnis `cargo build --locked --release` ausführen. Die Datei `target/release/dim.exe` bzw. `target/release/dim` in ein geschütztes Programmverzeichnis kopieren.
2. Auf A Restic, Git und optional Git LFS sowie GitHub CLI in den vertrauenswürdigen PATH des Dienstkontos installieren. Auf B Rclone installieren. Getestet wurden Restic 0.20.0 und Rclone 1.76.1 unter Windows. Ein frischer Checkout enthält keine Fremdbinärdateien.
3. Beide Rechner im eigenen Tailnet anmelden. Mit `tailscale ip -4` B ermitteln. Die Beispiel-IP 127.0.0.2 in allen Dateien und Befehlen ersetzen. In [Tailscale](https://tailscale.com/kb/1018/acls) und der lokalen Firewall nur A auf B TCP 8788 und 8790 erlauben. Keine Portweiterleitung, kein Funnel. Die Anwendung prüft den IP-Bereich, die tatsächliche Tailscale-Route muss der Betreiber sicherstellen. HTTP nutzt die Verschlüsselung des Tunnels. Keine HTTP-Proxys für die internen Adressen verwenden.
4. Die Dateien unter [examples](examples) als private Konfiguration außerhalb der Projekte kopieren. Auf A Quelle und leeren Restore-Stamm anlegen, auf B ein leeres Verzeichnis /srv/dim/store. Der Unterordner app wird beim Initialisieren angelegt. IDs wie app müssen in folders, routes.B und stores übereinstimmen. stores.app bezeichnet den tatsächlichen Pfad unter dem Rclone-Stamm. Weitere Projekte erhalten eigene IDs und Routen. Weitere Computer über nodes und eigene Agentenkonfiguration registrieren. Nach Änderungen betroffene Prozesse neu starten.
5. Für jede Zeile der folgenden Tabelle einen eigenen zufälligen Wert aus 32 Zufallsbytes als Hex erzeugen, etwa über einen Passwortmanager. Nur den jeweils genannten Prozessen als Umgebungsvariable übergeben. Auf Debian eignen sich geschützte EnvironmentFile-Dateien außerhalb des Repositories, unter Windows ein Secret-Manager mit Prozessübergabe. Niemals Werte in Befehlsargumenten oder Git speichern.

| Name | Prozesse |
|---|---|
| DIM_ADMIN | Hub und menschlicher GUI-Administrator |
| DIM_READ | Hub und lesende Clients |
| DIM_OPERATOR | Hub und autorisierte Backup-Clients |
| DIM_A | Hub und Agent A |
| DIM_B | Hub und Agent B |
| DIM_STORE | Agent A und als RCLONE_PASS beim Speicherdienst B |
| DIM_RESTIC | ausschließlich Agent A, zusätzlich offline im Passwortmanager verwahren |

Ohne das Restic-Passwort ist die Wiederherstellung nicht möglich. In der JSON-Datei stehen die Namen der Variablen. Nicht benötigte Rollen dürfen entfallen. Änderungen an Rollen und Tokens erfolgen ausschließlich durch den lokalen Administrator.

### Dienste starten

Auf B in zwei separaten Diensten mit RCLONE_PASS für Rclone, DIM_B für den Agenten. Vor dem Start prüfen, dass RCLONE_PASS gesetzt ist. Das Zielkonto erhält nur Rechte auf den dedizierten Speicher.

```sh
test -n "$RCLONE_PASS" && rclone serve restic /srv/dim/store --addr 127.0.0.2:8790 --user dim
dim /etc/dim/target.json
```

Unter Debian pro Prozess eine systemd-Unit mit passendem User, absolutem ExecStart, After=tailscaled.service, EnvironmentFile, WorkingDirectory und Restart=on-failure verwenden. Für Windows über die Aufgabenplanung je eine Aufgabe beim Systemstart mit separatem Konto, festem Arbeitsverzeichnis und Neustart bei Fehler anlegen. Zeitlimit für lang laufende Aufgaben deaktivieren. Beispielaufrufe für zwei getrennte Prozesse auf A nach Einrichtung ihrer Umgebung

```powershell
dim.exe C:\DIM\source.json
dim.exe C:\DIM\hub.json
```

Der Hub benötigt ein beschreibbares, privates Arbeitsverzeichnis für dim.sqlite und WAL. Genau eine Hub-Instanz je Datenbank betreiben. Der Agent braucht einen beschreibbaren RESTIC_CACHE_DIR außerhalb der Quellen. Quellordner möglichst nur lesbar einbinden. Kein Dienst benötigt Administratorrechte.

### Erste Sicherung

- http://127.0.0.1:8787 öffnen, mit dem Admin-Token anmelden und beide Rechner unter Computers prüfen.
- Unter Projects einen Auftrag mit eindeutiger ID anlegen. Freigegebene Ordner wählen. Der optionale GitHub-Link hat das Format owner/name. Zunächst Intervall 0 wählen.
- Unter Backups bei neuem Repository einmal Initialisieren, in Activity & Logs auf ok warten. Dann Sichern, anschließend Prüfen. Bei vorhandenen Repositories zuerst Snapshots abfragen.
- Intervall in Stunden unter Projects einstellen. Der Scheduler prüft alle 30 Sekunden, ab Speichern oder letztem Start. Fehlgeschlagene geplante Sicherungen versucht er nach fünf Minuten erneut. Pro Quelle läuft höchstens eine Restic-Operation. Parallelversuche können als offline erscheinen. Aufträge zeitlich versetzen.
- Standardmäßig entfallen node_modules, target, __pycache__, .cache und *.tmp. Eigene Restic-Muster stehen in exclude. Diese Regeln vor dem ersten Backup gegen die Projektstruktur prüfen. Git-Daten und vorhandene LFS-Objekte gehören zum Backup. Fehlende LFS-Inhalte werden nicht nachgeladen.
- Die Reserve in MiB blockiert Starts bei zu wenig freiem Platz auf dem Zielvolume. Sie ist keine Vorhersage des Platzbedarfs. Die Aufbewahrung zeigt per forget --dry-run, welche Snapshots außerhalb der letzten N liegen. DIM führt keine Löschung und kein prune aus.

## Wiederherstellung und Störungen

Unter Backups → Snapshots die gewünschte Version wählen. Für eine einzelne Datei den exakten Snapshot-Pfad wie /src/main.rs angeben. Für das ganze Projekt die Eingabe leer lassen. Bestätigen und den Status in Activity & Logs kontrollieren. Die Quelle legt restore-<Unixzeit in Nanosekunden> im konfigurierten Wiederherstellungsverzeichnis an. Restic prüft die wiederhergestellten Daten und überschreibt nichts. Gewünschte Dateien vor manueller Übernahme vergleichen. Teilverzeichnisse aus abgebrochenen Restores als unvollständig behandeln.

Bei Ausfall von A einen Ersatzagenten mit identischer Projekt-ID, bestehender Zielroute, leerem freigegebenem Quellordner, neuem Restore-Verzeichnis und den gesicherten Zugangsdaten registrieren. Auftrag mit Intervall 0 einrichten und vorhandene Snapshots abrufen. Keine Neuinitialisierung durchführen.

Bei Verbindungsabbruch zunächst laufende Restic-Wiederholungen abwarten. Bei endgültigem Fehler Netzwerk und Speicher prüfen, erneut sichern und vollständig prüfen. Restic kann vorhandene Daten wiederverwenden. Es gibt keinen garantierten bytegenauen Wiederanlauf. Nach Hub-Neustart als interrupted markierte Aufträge können auf A noch laufen. Vor erneutem Start kontrollieren. Bei beschädigten Daten Schreibvorgänge aussetzen, Repository erhalten und eine unabhängige Kopie prüfen.

## Architektur und Sicherheit

Browser und MCP verwenden POST /api mit Authorization Bearer und JSON wie `{"op":"get_backup_status","args":{"id":"demo"}}`. Der Hub prüft Rollen und protokolliert Aufträge in SQLite. Die Agenten akzeptieren nur das jeweilige Hub-Token. Die Quelle übersetzt freigegebene IDs in lokale Pfade und feste Zielrouten. Der Datenstrom läuft direkt von Restic zu [Rclone serve restic](https://rclone.org/commands/rclone_serve_restic/). [Restic](https://restic.readthedocs.io/en/stable/100_references.html) bietet SHA-256 für Blöcke, Deduplizierung, Verschlüsselung und Kompression mit Repositoryformat 2. Die Integritätsprüfung liest alle Daten. [Wiederherstellung](https://restic.readthedocs.io/en/stable/050_restore.html) nutzt restore --verify. Google Drive ist nicht aktiviert. Eine spätere Integration benötigt einen gesondert freigegebenen Backendtyp.

- Reader liest sämtliche registrierten Metadaten einschließlich privater Repositoryinformationen. Operator darf zusätzlich sichern und prüfen. Admin darf Aufträge speichern, initialisieren und in neue Ordner wiederherstellen. Keine Shell, Git-Schreibaktionen, Überschreibungen oder Rechteänderungen per MCP.
- Dashboard-Bewertung anhand der letzten 100 Aktivitäten, bei manuellen Aufträgen mit 24 Stunden als Schwelle. Sie ist eine Heuristik und erkennt keine nachträglichen Dateiänderungen. Bei offline geschalteten Agenten fehlen deren unregistrierte Ordner. Git-Status separat abrufen.
- Alle Leser können Metadaten und Commit-Nachrichten aller für das Hub-Konto sichtbaren Repositories abrufen, auch ohne Projektverknüpfung. GitHub läuft über gh api mit dem Konto des Hub-Dienstes. [gh auth login](https://cli.github.com/manual/gh_auth_login) nur mit funktionierendem System-Schlüsselspeicher nutzen und per gh auth status prüfen, da gh sonst Klartextspeicherung verwenden kann. Alternativ ein minimales Lesetoken als GH_TOKEN nur dem Hub übergeben. DIM speichert keine GitHub-Tokens. pushed_at gilt für das Repository. Git-Listen sind lokal auf 50 Zeilen, GitHub-Details auf 30 Einträge begrenzt.
- Lokale Git-Abfragen sind standardmäßig aus. Nur für eine vertrauenswürdige Quelle wie app das Feld `"trusted_git": {"app": true}` auf der obersten Ebene von source.json ergänzen. Git kann projektspezifische Filter ausführen. Der Agent prüft vorab auf Links und Windows-Reparse-Points und verweigert bei Fund den gesamten Baum. Auch ausgeschlossene Verzeichnisse werden geprüft. Die Prüfung schützt nicht atomar gegen gleichzeitige Pfadwechsel, Hardlinks oder fremde Mounts. Konto- und Dateisystemisolation bleiben erforderlich. Speicher, Restore-Stamm und Programmverzeichnis gegen fremde Schreibzugriffe schützen.
- Das Audit enthält Rolle, Zeit, Auftrag, Aktion und Ergebnis der Hub-Schreibvorgänge. Es ist lokal veränderbar und erfasst keine direkten Eingriffe in Agenten, Dateien oder Rclone. Rclone-Zugang ist privilegiert. Unabhängige Offline-Kopie vorhalten. Keine Produktionsfreigabe für nicht vertrauenswürdige Mehrbenutzerumgebungen.

## MCP über stdio

Im Coding-Client den absoluten Programmpfad mit Argument mcp konfigurieren. DIM_HUB auf 127.0.0.1:8787 und DIM_MCP über den Secret-Mechanismus auf den Wert von DIM_READ oder DIM_OPERATOR setzen. Keine Agenten- oder Admin-Schlüssel weitergeben. JSON-RPC über einzelne Zeilen, Protokollversion 2025-06-18.

| Tools | Eingabe und Ergebnis |
|---|---|
| list_computers | {} → Rechner, Freigaben, Auslastung und letzter Kontakt |
| get_computer_status, get_storage_usage | id des Rechners → Status einschließlich Volumes |
| list_projects, list_backup_jobs | {} → Projekte mit Auftrags-ID, Zuordnung und Zeitplan |
| get_project_status | Auftrags-id → lokaler Git-Status, Branches, Commits, Tags, LFS |
| list_repositories | optional page ab 1 → bis zu 100 GitHub-Repositories |
| get_repository_status | repo als owner/name → Details, letzter Push, Branches, Tags, Commits |
| start_backup, verify_backup | Auftrags-id → asynchrone run-Nummer, Operator erforderlich |
| get_backup_status | Auftrags-id → letzte 100 Ereignisse, über run zuordnen |
| list_snapshots | Auftrags-id → Restic-Snapshots mit vollständigen IDs |

Das Feld für alle IDs heißt `id`. Beispiel für tools/call mit Operator-Rechten

```json
{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"start_backup","arguments":{"id":"demo"}}}
```

## Tests

`cargo test --locked` prüft Adress- und ID-Grenzen. Nach `cargo build --locked` startet `python test.py` einen isolierten Integrationstest mit temporärem Repository. Git, Restic, Rclone und Python müssen verfügbar sein. Der Test beschädigt ausschließlich einen selbst erzeugten Test-Pack. Er prüft API-Rechte, MCP, Git-Änderungen, Reserve, Snapshots, Ausschlüsse, vollständige und selektive Wiederherstellung, Verbindungsausfall und Korruption. Er ersetzt weder einen echten ENOSPC-Test noch einen Test auf zwei physischen Geräten.

## Lizenz und externe Komponenten

Der DIM-Quellcode steht unter der [MIT-Lizenz](LICENSE). Das Quellarchiv enthält keine ausführbaren Programme, eingebetteten Paketquellen oder Test-Backups. Cargo löst die in Cargo.lock aufgeführten Pakete separat auf. Für diese Pakete sowie für die separat installierten Programme Restic, Rclone, Git, Git LFS und GitHub CLI gelten deren eigene Lizenzen. Wer kompilierte Programme verteilt, muss die dafür geltenden Lizenz- und Hinweispflichten gesondert prüfen.
