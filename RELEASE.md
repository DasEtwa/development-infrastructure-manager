# DIM v0.1.0-beta.1

Quellcode-Beta für isolierte Tests mit vertrauenswürdigen Verzeichnissen. Keine Fremdbinärdateien enthalten. Restic, Rclone, Git und optional gh werden getrennt installiert.

Unter Windows mit zwei lokalen Agenten und synthetischen Daten geprüft wurden die Rollen, der MCP-Lesezugriff, inkrementelle Snapshots, die Speicherreserve, ein kurzer Verbindungsabbruch, Erkennung eines beschädigten Packs sowie vollständige und selektive Wiederherstellung. Der Test vergleicht SHA-256 für zwei wiederhergestellte Dateien.

Offen bleiben ein echter Zwei-Rechner-Test über Tailscale, Debian-Betrieb, ein tatsächlich volles Volume, Live-GitHub-Zugriff und interaktive Browserprüfung. Die Aufbewahrung ist eine Vorschau. Die Pfadprüfung schützt nicht gegen konkurrierende Manipulationen. Keine Produktivdaten einsetzen. Der Workflow ist für Windows und Ubuntu vorgesehen. Ergebnisse müssen am konkreten Commit geprüft werden.
