# BordAnalizer3D

[Português](README.md) · [English](README.en.md) · [Français](README.fr.md)

**Der Schaltplan auf der einen Seite, die Leiterplatte in 3D auf der anderen, Lage für Lage. Ein Klick auf der einen Seite wählt dasselbe Element auf der anderen.**

![Bauteil U2 im Schaltplan, auf der 3D-Leiterplatte und im Datenfenster ausgewählt](docs/img/03-componente.png)

Die Bildschirmfotos zeigen das Programm auf Portugiesisch. Die Oberfläche gibt es auch auf Deutsch, Englisch und Französisch.

## Das Problem

Eine fertige Leiterplatte zu verstehen kostet meist zwei Fenster und viel Geduld:

- Der Schaltplan sagt, **was** verbunden ist. Die Leiterplatte sagt, **wo**. Den Widerstand aus dem Schaltplan auf der Leiterplatte zu finden, oder umgekehrt, heißt, den Bezeichner mit den Augen zu suchen.
- Auf einer Leiterplatte mit 4, 6 oder 8 Lagen verschwindet die Leiterbahn in einem Via. Wohin führt sie? Auf welcher Innenlage?
- Das Projekt stammt aus einem anderen Programm. Wer KiCad nutzt, bekommt eine Altium-Datei, und wer die Leiterplatte nur **ansehen** muss, hat keine Lizenz für das Programm, in dem sie entstanden ist.
- Das Projekt nur zum Nachsehen im Bearbeitungsprogramm zu öffnen ist riskant: einmal versehentlich gezogen, und die Datei ist verändert.

## Was das Programm tut

Man öffnet die Leiterplattendatei. Der Schaltplan desselben Projekts wird mitgeladen.

| | |
|---|---|
| **Kreuzauswahl** | Klick auf ein Bauteil, einen Pin oder eine Leiterbahn, im Schaltplan oder auf der Leiterplatte. Die andere Seite fährt zum selben Element und hebt es hervor. |
| **Lagen** | Alle Kupferlagen erscheinen in 3D, auch die inneren. Jede lässt sich ein- und ausschalten oder einzeln anzeigen. |
| **Lagen auseinanderziehen** | Ein Regler rückt die Lagen voneinander ab. Das gewählte Netz erscheint auf jeder Lage, mit den Vias, die es von einer zur nächsten führen. |
| **Daten des Elements** | Ein schwebendes Fenster zeigt die Pins und Netze des Bauteils, wohin das Netz führt und die Maße des Kupfers. |
| **Suche** | `Strg+F` findet ein Bauteil oder Netz nach Name oder Wert. |
| **Nur lesen** | Die Leiterplatten- und Schaltplandateien werden nie verändert. Das Programm hat keine Bearbeitungsfunktion und keine künstliche Intelligenz, die an der Leiterplatte etwas ändert. |

Leiterplattenformate: **KiCad**, **Altium**, **Eagle/Fusion**, **ODB++** und **IPC-2581**.
Schaltplanformate: **KiCad 6 oder neuer**, **Altium** und **Eagle**.

### Ein Netz, auf allen Lagen

![4-Lagen-Leiterplatte mit auseinandergezogenen Lagen](docs/img/11-separadas.png)

### Eine Innenlage allein, mit Klick auf die Fläche

![Innenlage In1.Cu einzeln angezeigt und die GND-Fläche ausgewählt](docs/img/13-camada-interna.png)

Die Bilder mit 4 Lagen zeigen die [bitaxeUltra](https://github.com/skot/bitaxe) von Skot, veröffentlicht unter CERN-OHL-S-2.0. Die übrigen zeigen den Sniffer-CAN, eine Leiterplatte des Autors dieses Repositorys.

## Eine ausführbare Datei, in Rust

Ab Version 0.2 ist das ganze Programm in Rust geschrieben: die Leser der fünf Leiterplatten- und der drei Schaltplanformate, die Vereinigung des Kupfers, die Verknüpfung von Schaltplan und Leiterplatte, die Daten der Fenster, die Sprachen und das Fenster. Das Ergebnis ist **eine ausführbare Datei von etwa 10 MB**, ohne Python und ohne weitere Installation.

| | Version 0.1 (Python) | Version 0.2 (Rust) | Version 0.3 (Rust, optimiert) |
|---|---|---|---|
| Installationsprogramm | 173 MB | 75 MB, davon 70 MB die Bibliothek der 3D-Modelle | 76 MB |
| Programm ohne die 3D-Bibliothek | etwa 100 MB, mit Python und Qt | 15 MB | 10 MB |
| Leiterplatte mit 8 Lagen und 16 020 Leiterbahnen öffnen und die 3D-Ansicht vorbereiten | 3,4 s | 0,95 s | 0,32 s |
| Speicherbedarf beim Öffnen dieser Leiterplatte | nicht gemessen | 314 MB | 60 MB |
| Zeichenaufrufe pro Bild bei dieser Leiterplatte | nicht gemessen | 743 | 40 |

Gemessen auf demselben Rechner mit 2 Kernen und derselben Leiterplatte (Jetson Nano Baseboard, ein öffentliches Projekt von Antmicro).

Version 0.3 behält Bildschirm und Funktionen bei und senkt Zeit, Speicherbedarf und die Arbeit der Grafikkarte. [How it works](docs/como-funciona.en.md#measured-times) zeigt, woher jeder Gewinn kommt (auf Englisch).

Der Bildschirm ist weiterhin eine Seite (HTML, CSS und [three.js](https://threejs.org)), die in einem nativen Fenster von der Browserkomponente von Windows (WebView2) angezeigt wird. So arbeiten auch Programme, die mit Tauri gebaut sind. Die Seite zeichnet nur: Alles Lesen von Dateien und alles Rechnen geschieht in Rust. [How it works](docs/como-funciona.en.md) erklärt jeden Teil (auf Englisch).

## Unter Windows installieren

1. `BordAnalizer3D-Setup-x.y.z.exe` von der [Versionsseite](../../releases/latest) herunterladen.
2. Das Installationsprogramm ausführen. Administratorrechte sind nicht erforderlich.
3. Windows kann warnen, dass der Herausgeber unbekannt ist, weil das Installationsprogramm nicht digital signiert ist. **Weitere Informationen** und **Trotzdem ausführen** wählen.

Das Programm nutzt WebView2, das in Windows 11 und in aktuellen Installationen von Windows 10 enthalten ist. Fehlt es, öffnet sich der Bildschirm im Standardbrowser des Rechners, mit denselben Funktionen.

Wer nicht installieren möchte, lädt die `.zip`-Datei von derselben Seite, entpackt sie und startet `BordAnalizer3D.exe`.

## In einer Minute

1. **Leiterplatte öffnen** (oder die Datei in das Fenster ziehen).
2. Im Schaltplan auf ein Bauteil klicken. Die Leiterplatte fährt dorthin, und das Fenster **Daten** zeigt die Pins.
3. Auf die Zeile eines Pins klicken. Der Pin wird auf beiden Seiten markiert. Ein Klick auf den Netznamen folgt dem Netz.
4. Im Fenster **Lagen** den Regler **Lagen auseinanderziehen** bewegen und mit **Einzeln** eine Lage allein ansehen.

Das [Benutzerhandbuch](docs/guia.de.md) erklärt jeden Teil des Bildschirms, mit Bildern.

## Dokumentation

| Dokument | Inhalt |
|---|---|
| [Benutzerhandbuch](docs/guia.de.md) | Der Bildschirm, die Fenster, die Lagen, die Suche und die Tastenkürzel. Auch auf [Portugiesisch](docs/guia.md), [Englisch](docs/guia.en.md) und [Französisch](docs/guia.fr.md) |
| [How it works](docs/como-funciona.en.md) | Aufbau, Verknüpfung von Schaltplan und Leiterplatte, Zusammenspiel von Fenster und Bildschirm, gemessene Zeiten und Grenzen (Englisch und [Portugiesisch](docs/como-funciona.md)) |
| [Development](docs/desenvolvimento.en.md) | Bauen, Testen, Bildschirm bündeln, Vergleich mit der Vorversion und Installationsprogramm (Englisch und [Portugiesisch](docs/desenvolvimento.md)) |
| [Versionsverlauf](CHANGELOG.md) | Was sich in jeder Version geändert hat (Portugiesisch) |
| [Hinweise zu Dritten](AVISOS-DE-TERCEIROS.md) | Lizenzen der verwendeten Bibliotheken und 3D-Modelle (Portugiesisch) |

## Aus dem Quelltext bauen

```sh
git clone https://github.com/Salasario20/BordAnalizer3D
cd BordAnalizer3D
cargo run --release -- testes/Sniffer-CAN.kicad_pcb
```

Benötigt wird [Rust](https://rustup.rs). Unter Linux zusätzlich die Entwicklungsbibliotheken von GTK 3 und WebKitGTK 4.1. Einzelheiten stehen in [Development](docs/desenvolvimento.en.md).

## Grenzen

- Das Programm zeigt und misst. Es prüft keine Entwurfsregeln und berechnet weder Strom noch Temperatur noch Impedanz. Dafür gibt es den [Analisador de PCB](https://github.com/Salasario20/AnalisadorPCB) desselben Autors.
- Gerber wird nicht angenommen: Es nennt weder Bauteile noch Netze. Boardview-Dateien aus der Reparaturpraxis (`.bdv`, `.fz`, `.cad`) werden ebenfalls nicht gelesen.
- Blind- und vergrabene Vias werden in der Netzhervorhebung von einer Außenseite zur anderen gezeichnet, weil das interne Modell nicht festhält, auf welchen Lagen ein Via beginnt und endet. Das Kupfer jeder Lage ist immer das der Datei.
- Die Höhe von Bauteilen ohne 3D-Modell ist geschätzt. Das Programm nennt, wie viele Bauteile das betrifft.
- Ein Schaltplan aus KiCad 5 oder älter muss im aktuellen KiCad neu gespeichert werden.

## Sprachen

Portugiesisch, Englisch, Deutsch und Französisch. Die Sprache folgt der von Windows und lässt sich in den **Einstellungen** ändern.

![Bildschirm auf Deutsch](docs/img/20-de.png)

## Lizenz

[GPL-3.0](LICENSE). Bibliotheken Dritter behalten ihre eigenen Lizenzen, aufgeführt in [AVISOS-DE-TERCEIROS.md](AVISOS-DE-TERCEIROS.md).
