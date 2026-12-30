# Benutzerhandbuch

[Zurück zum Anfang](../README.de.md) · [Português](guia.md) · [English](guia.en.md) · [Français](guia.fr.md)

Die Bildschirmfotos zeigen das Programm auf Portugiesisch. Die Bezeichnungen in diesem Handbuch sind die der deutschen Oberfläche.

## Inhalt

1. [Eine Leiterplatte öffnen](#1-eine-leiterplatte-öffnen)
2. [Der Bildschirm](#2-der-bildschirm)
3. [Auswählen: Bauteil, Pin und Netz](#3-auswählen-bauteil-pin-und-netz)
4. [Das Fenster Daten](#4-das-fenster-daten)
5. [Das Fenster Lagen](#5-das-fenster-lagen)
6. [Der Schaltplan](#6-der-schaltplan)
7. [Die Leiterplatte in 3D](#7-die-leiterplatte-in-3d)
8. [Suche](#8-suche)
9. [Fenster verschieben, einklappen und schließen](#9-fenster-verschieben-einklappen-und-schließen)
10. [Einstellungen](#10-einstellungen)
11. [Tastenkürzel](#11-tastenkürzel)
12. [Meldungen und was zu tun ist](#12-meldungen-und-was-zu-tun-ist)
13. [Wo das Programm seine Daten ablegt](#13-wo-das-programm-seine-daten-ablegt)
14. [Leistung](#14-leistung)

## 1. Eine Leiterplatte öffnen

![Startbildschirm](img/01-inicio.png)

Wählen Sie **Leiterplatte öffnen** oder ziehen Sie die Datei in das Fenster. `Strg+O` bewirkt dasselbe.

| Ursprungsprogramm | Leiterplattendatei | Mitgelesener Schaltplan |
|---|---|---|
| KiCad 6 oder neuer | `.kicad_pcb` oder `.kicad_pro` | `.kicad_sch`, mit den hierarchischen Blättern |
| Altium | `.PcbDoc` oder `.PrjPcb` | Die `.SchDoc`-Dateien des Projekts |
| Eagle und Fusion | `.brd` | `.sch` |
| ODB++ | `.tgz`, `.tar`, `.gz`, `.zip` oder der in das Fenster gezogene Ordner | Das Format enthält keinen Schaltplan |
| IPC-2581 | `.xml` oder `.cvg` | Das Format enthält keinen Schaltplan |

Der Schaltplan wird im Ordner der Leiterplatte unter demselben Namen gesucht. Bei anderem Namen dient **Schaltplan öffnen**: Die Wahl wird für diese Leiterplatte gespeichert.

Ein Schaltplan, der nicht zur Leiterplatte gehört, wird abgelehnt. Das Programm vergleicht Bauteile und Pins beider Dateien: Stimmt die Mehrheit nicht überein, wird der Schaltplan nicht geladen, und die Meldung nennt den Grund.

Die Dateien werden **nur zum Lesen** geöffnet. Wird die Leiterplatte oder der Schaltplan im Ursprungsprogramm erneut gespeichert, aktualisiert sich der Bildschirm von selbst und behält die Kameraposition.

## 2. Der Bildschirm

![Geöffnete Leiterplatte, links der Schaltplan, rechts die 3D-Ansicht](img/02-aberta.png)

| Teil | Zweck |
|---|---|
| **Schaltplan** (links) | Zeichnung des Schaltplans, mit Zoom und Verschieben |
| **Leiterplatte in 3D** (rechts) | Die Leiterplatte mit Lagen, Bauteilen und Bestückungsdruck |
| **Daten** (schwebendes Fenster) | Daten des gewählten Elements |
| **Lagen** (schwebendes Fenster) | Kupferlagen und Anzeigeoptionen |
| **Obere Leiste** | Suche, Schaltflächen zum Ein- und Ausblenden des Schaltplans und der Fenster, Einstellungen und **Leiterplatte öffnen** |

Der Teiler zwischen Schaltplan und Leiterplatte lässt sich ziehen. Ein Doppelklick teilt das Fenster in der Mitte.

Hat die Leiterplatte keinen Schaltplan, füllt die 3D-Ansicht das ganze Fenster. Die Schaltfläche **Schaltplan** zeigt den Schaltplanbereich mit der Schaltfläche **Schaltplan öffnen**.

## 3. Auswählen: Bauteil, Pin und Netz

Die Auswahl gilt für beide Seiten. Die Seite, auf der geklickt wurde, bleibt stehen. Die andere Seite fährt zum Element.

| Klick auf | Ausgewählt wird |
|---|---|
| Körper oder Bezeichner eines Bauteils im Schaltplan | Das Bauteil |
| Leitung, Label oder Pin im Schaltplan | Das Netz |
| Bauteil auf der Leiterplatte | Das Bauteil |
| Leiterbahn, Pad, Via oder Fläche auf der Leiterplatte | Das Netz. Das Fenster nennt, was am Klickpunkt liegt und auf welcher Lage |
| Zeile eines Pins im Fenster **Daten** | Der Pin, auf beiden Seiten markiert |
| Leere Fläche oder `Esc` | Hebt die Auswahl auf |

![Bauteil ausgewählt](img/03-componente.png)

Bei einer Auswahl werden die übrigen Bauteile der Leiterplatte durchscheinend, damit das Kupfer sichtbar wird.

## 4. Das Fenster Daten

### Ohne Auswahl

Zeigt Größe und Dicke der Leiterplatte, die Kupferlagen, die Zahl der Bauteile und Netze sowie die Hinweise aus dem Einlesen der Datei.

### Bauteil

- Typ, Gehäuse, Beschreibung, Seite, Position und Drehung. Die Position ist dieselbe wie im Ursprungsprogramm.
- **Pins**: Nummer, Name und Netz jedes Pins. Der Name stammt aus der Leiterplattendatei oder, wenn sie ihn nicht enthält, aus dem Symbol im Schaltplan.

![Im Fenster gewählter Pin, im Schaltplan und auf der Leiterplatte markiert](img/04-pino.png)

Ein Klick auf die **Zeile** des Pins markiert ihn im Schaltplan und auf der Leiterplatte. Ein Klick auf den **Netznamen** wählt das Netz.

### Netz

![Versorgungsnetz ausgewählt](img/05-rede.png)

| Feld | Bedeutung |
|---|---|
| Kennzeichnung | **GND**, **Versorgung** oder **Signal**. Bei Versorgung ist die Spannung die aus dem Netznamen |
| Auf der Leiterplatte gewählter Punkt | Erscheint, wenn die Auswahl aus einem Klick auf die Leiterplatte stammt: Pin, Via, Leiterbahn mit Breite oder Kupferfläche, und die Lage |
| Verbundene Pins | Zahl der Bauteilpins am Netz |
| Leiterbahnlänge | Summe der Längen aller Leiterbahnsegmente des Netzes |
| Leiterbahnbreiten | Alle verwendeten Breiten |
| Vias | Zahl der Vias des Netzes |
| Kupfer je Lage | Je Lage: Zahl und Länge der Leiterbahnen, Breiten und die Fläche der Kupferflächen |
| Wohin das Netz führt | Jedes angeschlossene Bauteil mit seinen Pins. Ein Klick öffnet das Bauteil |

Die Schaltfläche **←** führt zum vorherigen Element zurück. Der Verlauf behält die letzten 40 Elemente.

## 5. Das Fenster Lagen

![Auseinandergezogene Lagen einer 4-Lagen-Leiterplatte](img/11-separadas.png)

| Bedienelement | Wirkung |
|---|---|
| **Lagen auseinanderziehen** | Rückt die Lagen voneinander ab. Bei 0 % ist die Leiterplatte zusammengesetzt, in der wirklichen Dicke |
| Kästchen jeder Lage | Blendet das Kupfer dieser Lage und ihre Isolierschicht ein oder aus |
| **Einzeln** | Zeigt nur diese Lage. Ein zweiter Klick zeigt alle |
| **Alle anzeigen** | Schaltet alle Lagen ein |
| **Bauteile** | Bauteilkörper |
| **Bauteilbezeichner** | Namen über den Bauteilen |
| **Bestückungsdruck** | Zeichnung und Text des Bestückungsdrucks |
| **Lötstoppmaske** | Ausgeschaltet zeigt sie das blanke Kupfer der Außenseiten und das Trägermaterial |
| **Trägermaterial** | Ausgeschaltet bleibt nur das Kupfer |
| **Eine Farbe je Lage** | Färbt jede Lage in der Farbe der Legende |
| **Farbe der Maske** | Blau, Grün, Schwarz, Rot oder Weiß |

Die Position jeder Lage innerhalb der Leiterplattendicke stammt aus dem Lagenaufbau der Datei. Enthält die Datei keinen Lagenaufbau, werden die Lagen gleichmäßig verteilt.

Das Ausblenden der obersten Lage blendet auch aus, was auf ihr liegt: Bauteile, Bestückungsdruck und Pads dieser Seite. Dasselbe gilt für die unterste Lage.

### Einem Netz durch die Lagen folgen

1. Das Netz auswählen.
2. **Lagen auseinanderziehen** bewegen.

Das Netz erscheint auf jeder Lage in der Farbe der Lage. Die Vias des Netzes erscheinen als Zylinder von einer Außenseite zur anderen.

![Blankes Kupfer mit hervorgehobenem GND auf allen Lagen](img/14-cobre-nu.png)

### Eine Innenlage ansehen

Bei der Lage **Einzeln** wählen und danach **Oben**. Der Klick auf das Kupfer funktioniert wie auf den Außenseiten.

![Einzeln angezeigte Innenlage](img/13-camada-interna.png)

![Eine Farbe je Lage](img/12-uma-cor-por-camada.png)

## 6. Der Schaltplan

| Aktion | Wie |
|---|---|
| Verschieben | Ziehen |
| Zoom | Mausrad, oder `+` und `-` bei fokussiertem Schaltplan |
| Ganzes Blatt | **Einpassen** oder `Pos1` |
| Blatt wechseln | Liste neben dem Dateinamen. Der Punkt **●** markiert die Blätter, die die Auswahl enthalten |
| In ein hierarchisches Blatt wechseln | Klick auf das Rechteck des Blatts |

Kommt die Auswahl von der Leiterplatte, wechselt der Schaltplan zum Blatt mit dem Element und stellt es in den Ausschnitt.

## 7. Die Leiterplatte in 3D

| Aktion | Wie |
|---|---|
| Drehen | Mit der linken Taste ziehen |
| Verschieben | Mit der rechten Taste ziehen |
| Zoom | Mausrad |
| Fertige Ansichten | **3D**, **Oben**, **Unten** |

Bauteile erscheinen mit dem 3D-Modell von KiCad, wenn das Projekt eines angibt. Die Modelle stammen aus dem Projektordner, aus dem installierten KiCad oder aus der mitgelieferten Bibliothek. Ein Bauteil ohne Modell erscheint in vereinfachter Form; die Anzahl steht in der unteren Ecke.

Liegen Fenster über der Leiterplatte, wird das Bild im freien Streifen zwischen ihnen zentriert.

## 8. Suche

![Suche nach „can“](img/06-busca.png)

`Strg+F` setzt den Cursor in das Suchfeld. Gesucht wird im Bezeichner und im Wert der Bauteile und im Namen der Netze. `↑` und `↓` gehen durch die Liste, `Enter` wählt aus, `Esc` bricht ab.

## 9. Fenster verschieben, einklappen und schließen

| Aktion | Wie |
|---|---|
| Verschieben | An der Titelleiste ziehen |
| Größe ändern | Die untere rechte Ecke ziehen |
| Einklappen | Schaltfläche **–** oder Doppelklick auf die Titelleiste |
| Schließen | Schaltfläche **×**. Die Schaltflächen **Daten** und **Lagen** der oberen Leiste öffnen wieder |

Position, Größe und Zustand jedes Fensters werden gespeichert. **Einstellungen > Fenster an die Standardposition zurücksetzen** macht die Änderungen rückgängig.

Das Auswählen eines Elements öffnet das Fenster **Daten** wieder, falls es geschlossen ist.

## 10. Einstellungen

![Einstellungen](img/07-configuracoes.png)

| Option | Wirkung |
|---|---|
| Skalierung der Oberfläche | Von 60 % bis 200 % |
| Sprache | Portugiesisch, Englisch, Deutsch oder Französisch |
| Fenster | Setzt die Fenster an die Standardposition zurück |

![Bildschirm auf Deutsch](img/20-de.png)

## 11. Tastenkürzel

| Kürzel | Aktion |
|---|---|
| `Strg+O` | Leiterplatte öffnen |
| `Strg+F` | Suche |
| `Esc` | Hebt die Auswahl auf, schließt die Einstellungen oder bricht die Suche ab |
| `Strg` und `+`, `Strg` und `-`, `Strg` und `0` | Skalierung der Oberfläche |
| `Strg` und Mausrad | Skalierung der Oberfläche |
| `+`, `-`, `Pos1`, Pfeiltasten | Zoom, ganzes Blatt und Bewegung, bei fokussiertem Schaltplan |
| Pfeiltasten, bei fokussiertem Teiler | Ändern die Breite des Schaltplans |

## 12. Meldungen und was zu tun ist

| Meldung | Ursache und Lösung |
|---|---|
| Schaltplan neben der Leiterplatte nicht gefunden | Im Ordner liegt kein Schaltplan mit demselben Namen. **Schaltplan** und **Schaltplan öffnen** verwenden |
| Der Schaltplan … passt nicht zu dieser Leiterplatte | Bauteile und Pins des Schaltplans stimmen nicht mit denen der Leiterplatte überein. Prüfen, ob es die Datei desselben Projekts und derselben Revision ist |
| Der Schaltplan … stammt aus KiCad 5 oder älter | Den Schaltplan im aktuellen KiCad öffnen und speichern |
| Die Kupferflächen sind nicht gefüllt | Die Datei wurde ohne Füllung gespeichert. Im Ursprungsprogramm füllen (in KiCad Taste `B`) und speichern |
| Gerber enthält nur die Kupferzeichnung | Gerber nennt weder Bauteile noch Netze. Die Leiterplattendatei öffnen oder als ODB++ oder IPC-2581 exportieren |
| N Bauteile ohne 3D-Modell | Das Projekt gibt für diese Bauteile kein Modell an, oder die Modelldatei wurde nicht gefunden. Die gezeigte Form ist vereinfacht |
| Dieser Computer hat keine 3D-Beschleunigung bereitgestellt | Die 3D-Ansicht steht nicht zur Verfügung. Schaltplan und Daten funktionieren weiter. Den Grafiktreiber aktualisieren |
| Das Programm hat nicht geantwortet | Der Bildschirm hat den Kontakt zum Programm verloren. Das Fenster schließen und BordAnalizer3D erneut öffnen |
| Der Bildschirm öffnet sich im Browser statt im eigenen Fenster | WebView2 fehlt auf diesem Windows. Das Programm läuft über den Browser. Für das eigene Fenster [WebView2](https://developer.microsoft.com/microsoft-edge/webview2/) installieren |

Öffnet sich das Programm nicht, nennt die Datei `registro.txt` im Datenordner den Grund.

## 13. Wo das Programm seine Daten ablegt

Ordner `%APPDATA%\BordAnalizer3D` (unter Linux `~/.config/BordAnalizer3D`):

| Datei | Inhalt |
|---|---|
| `opcoes.json` | Sprache, Skalierung, Farbe der Maske, Teiler und Fenster |
| `recentes.json` | Die letzten 6 geöffneten Leiterplatten |
| `esquemas.json` | Der von Hand gewählte Schaltplan je Leiterplatte |
| `pecas3d/` | Bereits umgewandelte 3D-Modelle, damit das Öffnen beim nächsten Mal schneller geht |
| `registro.txt`, `registro-anterior.txt` | Meldungen des letzten und des vorletzten Starts, mit der Zeit, die jede Leiterplatte zum Öffnen brauchte |
| `navegador/` | Daten von WebView2 (Zwischenspeicher des Bildschirms) |

Im Projektordner wird keine Datei angelegt oder verändert.

## 14. Leistung

Ab Version 0.3 öffnet das Programm Leiterplatten in etwa einem Drittel der Zeit von Version 0.2 und braucht deutlich weniger Speicher. An der Bedienung ändert sich nichts.

### Wie lange es dauert

Gemessen auf einem Rechner mit 2 Kernen, vom Lesen der Datei bis die Leiterplatte für den Bildschirm bereit ist:

| Leiterplatte | Zeit | Speicher |
|---|---|---|
| 2 Lagen, 301 Leiterbahnen | 0,03 s | 16 MB |
| 4 Lagen, 3 817 Leiterbahnen | 0,18 s | 54 MB |
| 8 Lagen, 16 020 Leiterbahnen | 0,32 s | 60 MB |
| 10 Lagen, 47 627 Leiterbahnen, Datei mit 85 MB | 1,3 s | 186 MB |

Mit mehr Kernen ist die Zeit kürzer, weil das Lesen, die Vereinigung des Kupfers und die Vorbereitung der 3D-Ansicht parallel laufen.

### Die Zeit auf dem eigenen Rechner ablesen

Jede geöffnete Leiterplatte hinterlässt eine Zeile in der Datei `registro.txt` im Datenordner. Die Zeile ist auf Portugiesisch geschrieben:

```
[tela] placa aberta: 43 componentes, 2 camadas no 3D, esquema carregado; leitura 45 ms, cena 18 ms, tela 46 ms
```

| Teil | Was er misst |
|---|---|
| `leitura` | Lesen der Leiterplattendatei und Vereinigen des Kupfers jedes Netzes |
| `cena` | Vorbereiten der 3D-Ansicht: Bohrungen ausschneiden und das Kupfer in Dreiecke zerlegen |
| `tela` | Empfangen der 3D-Ansicht und Übergabe an die Grafikkarte |

Die Zeile davor, die mit `[tela] GPU` beginnt, nennt die verwendete Grafikkarte.

### Was das Programm von selbst tut

- **Gleiche Bauteile werden gemeinsam gezeichnet.** Eine Leiterplatte mit Tausenden Bauteilen kostet die Grafikkarte fast dasselbe wie eine mit Dutzenden.
- **Das Kupfer der Innenlagen wird nur gezeichnet, wenn es zu sehen ist.** Bei geschlossenen Lagen ist es verdeckt. Es erscheint mit **Lagen auseinanderziehen**, beim Ausschalten von **Trägermaterial** oder wenn eine Lage einzeln angezeigt wird.
- **Die Auflösung sinkt während der Bewegung**, wenn der Rechner das Bild nicht flüssig halten kann, und kehrt zurück, sobald die Leiterplatte stillsteht.
- **Die 3D-Modelle kommen nach der Leiterplatte.** Die Leiterplatte erscheint zuerst mit vereinfachten Bauteilen. Ein STEP-Modell wird beim ersten Mal umgewandelt und in `pecas3d/` für die nächsten Male aufbewahrt.

### Wenn das Bild schwerfällig wird

1. Die Lagen zusammenführen (**Lagen auseinanderziehen** auf 0 %) und **Trägermaterial** eingeschaltet lassen: So ist am wenigsten Kupfer zu zeichnen.
2. **Bauteile** im Fenster **Lagen** ausschalten, während die Leiterbahnen untersucht werden.
3. Das Fenster verkleinern oder den Schaltplan einklappen: weniger Bildpunkte zu zeichnen.
4. In `registro.txt` nachsehen, welche Grafikkarte das Programm verwendet. Bei einem Rechner mit zwei Grafikkarten lässt sich in Windows unter **Einstellungen > System > Anzeige > Grafik** die leistungsstarke für das Programm wählen.
