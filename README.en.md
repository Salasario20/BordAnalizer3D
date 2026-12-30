# BordAnalizer3D

[Português](README.md) · [Deutsch](README.de.md) · [Français](README.fr.md)

**The schematic on one side, the board in 3D on the other, layer by layer. A click on one side selects the same item on the other.**

![Component U2 selected in the schematic, on the 3D board and in the data panel](docs/img/03-componente.png)

The screenshots show the program in Portuguese. The interface is also available in English, German and French.

## The problem

Understanding a finished board usually takes two windows and a lot of patience:

- The schematic says **what** is connected. The board says **where**. Finding on the board the resistor you see in the schematic, or the other way round, means hunting for a reference designator by eye.
- On a 4, 6 or 8 layer board, a track enters a via and disappears. Where did it go? On which inner layer?
- The project came from another tool. A KiCad user receives an Altium file, and someone who only needs to **look** at the board has no licence for the tool it was made in.
- Opening the project in the editing tool just to look is risky: one accidental drag and the file has changed.

## What the program does

You open the board file. The schematic of the same project is loaded with it.

| | |
|---|---|
| **Cross-selection** | Click a component, pin or track, in the schematic or on the board. The other side goes to the same item and highlights it. |
| **Layers** | Every copper layer is shown in 3D, including the inner ones. Each can be switched on, off or isolated. |
| **Separate layers** | A slider moves the layers apart. The selected net is shown on every layer, with the vias that carry it from one to the next. |
| **Item data** | A floating panel shows the pins and nets of a component, where a net goes and the copper measurements. |
| **Search** | `Ctrl+F` finds a component or net by name or value. |
| **Read-only** | The board and schematic files are never changed. The program has no editing function, and no artificial intelligence touching the board. |

Board formats: **KiCad**, **Altium**, **Eagle/Fusion**, **ODB++** and **IPC-2581**.
Schematic formats: **KiCad 6 or later**, **Altium** and **Eagle**.

### One net, on every layer

![4-layer board with the layers spread apart](docs/img/11-separadas.png)

### An inner layer on its own, with a click on the plane

![Inner layer In1.Cu isolated and the GND plane selected](docs/img/13-camada-interna.png)

The 4-layer images show the [bitaxeUltra](https://github.com/skot/bitaxe) by Skot, published under CERN-OHL-S-2.0. The others show the Sniffer-CAN, a board by the author of this repository.

## One executable, written in Rust

From version 0.2 on, the whole program is written in Rust: the readers for the five board formats and the three schematic formats, the copper union, the link between schematic and board, the panel data, the languages and the window. The result is **one executable of about 15 MB**, with no Python and nothing else to install.

| | Version 0.1 (Python) | Version 0.2 (Rust) | Version 0.3 (Rust, optimised) |
|---|---|---|---|
| Installer | 173 MB | 75 MB, of which 70 MB are the 3D model library | 76 MB |
| Program, without the 3D library | about 100 MB, with Python and Qt | 15 MB | 10 MB |
| Open an 8-layer board with 16,020 tracks and prepare the 3D view | 3.4 s | 0.95 s | 0.32 s |
| Memory used to open that board | not measured | 314 MB | 60 MB |
| Draw calls per frame, on that board | not measured | 743 | 40 |

Times measured on the same 2-core computer with the same board (Jetson Nano baseboard, a public Antmicro design).

Version 0.3 keeps the screen and the features and cuts time, memory and the work of the graphics card. [How it works](docs/como-funciona.en.md#measured-times) shows where each gain came from.

The screen is still a page (HTML, CSS and [three.js](https://threejs.org)), shown inside a native window by the browser component that ships with Windows (WebView2). This is the same arrangement used by Tauri applications. The page only draws: all file reading and all calculation happen in Rust. [How it works](docs/como-funciona.en.md) explains each part.

## Installing on Windows

1. Download `BordAnalizer3D-Setup-x.y.z.exe` from the [releases page](../../releases/latest).
2. Run the installer. Administrator rights are not required.
3. Windows may warn that the publisher is unknown, because the installer is not digitally signed. Choose **More info** and **Run anyway**.

The program uses WebView2, which ships with Windows 11 and with up-to-date Windows 10 installations. If it is missing, the screen opens in the computer's default browser, with the same functions.

If you prefer not to install, download the `.zip` from the same page, extract it and run `BordAnalizer3D.exe`.

## Using it in one minute

1. **Open board** (or drag the file onto the window).
2. Click a component in the schematic. The board goes to it and the **Data** panel lists its pins.
3. Click a pin row. The pin is marked on both sides. Click the net name to follow the net.
4. In the **Layers** panel, move **Separate layers** and use **Isolate** to see a single layer.

The [user guide](docs/guia.en.md) explains every part of the screen, with images.

## Documentation

| Document | Contents |
|---|---|
| [User guide](docs/guia.en.md) | The screen, the panels, the layers, search and shortcuts. Also in [Portuguese](docs/guia.md), [German](docs/guia.de.md) and [French](docs/guia.fr.md) |
| [How it works](docs/como-funciona.en.md) | Architecture, how the schematic is linked to the board, how the window talks to the screen, measured times and limits |
| [Development](docs/desenvolvimento.en.md) | Building, testing, bundling the screen, checking against the previous version and building the installer |
| [Changelog](CHANGELOG.md) | What changed in each version (in Portuguese) |
| [Third-party notices](AVISOS-DE-TERCEIROS.md) | Licences of the libraries and 3D models used (in Portuguese) |

## Building from source

```sh
git clone https://github.com/Salasario20/BordAnalizer3D
cd BordAnalizer3D
cargo run --release -- testes/Sniffer-CAN.kicad_pcb
```

You need [Rust](https://rustup.rs). On Linux, also the GTK 3 and WebKitGTK 4.1 development libraries. Details are in [Development](docs/desenvolvimento.en.md).

## Limits

- The program shows and measures. It does not check design rules and does not calculate current, temperature or impedance. For that there is [Analisador de PCB](https://github.com/Salasario20/AnalisadorPCB), by the same author.
- Gerber is not accepted: it carries neither components nor nets. Repair-shop boardview files (`.bdv`, `.fz`, `.cad`) are not read either.
- Blind and buried vias are drawn from one face to the other in the net highlight, because the internal model does not record on which layers each via starts and ends. The copper of each layer is always the copper in the file.
- The height of components without a 3D model is approximate. The program says how many components are in that condition.
- A schematic from KiCad 5 or earlier must be saved again in the current KiCad.

## Languages

Portuguese, English, German and French. The language follows Windows and can be changed in **Settings**.

![Screen in English](docs/img/20-en.png)

## Licence

[GPL-3.0](LICENSE). Third-party libraries keep their own licences, listed in [AVISOS-DE-TERCEIROS.md](AVISOS-DE-TERCEIROS.md).
