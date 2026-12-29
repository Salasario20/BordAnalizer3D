# BordAnalizer3D

[Português](README.md)

**The schematic on one side, the board in 3D on the other, layer by layer. A click on one side selects the same item on the other.**

![Net +3.3V selected in the schematic, on the 3D board and in the data panel](docs/img/20-en.png)

## The problem

- The schematic tells **what** is connected. The board tells **where**. Finding on the board the resistor you see in the schematic means searching for a reference designator by eye.
- On a 4, 6 or 8-layer board, a track enters a via and disappears. Which inner layer did it go to?
- The project was made in another tool, and whoever only needs to **look** at the board does not own a licence for it.
- Opening the project in the editing tool just to consult it is risky: one accidental drag and the file has changed.

## What the program does

You open the board file. The schematic of the same project is loaded with it.

| | |
|---|---|
| **Cross-selection** | Click a component, pin or track, in the schematic or on the board. The other side moves to the same item and highlights it. |
| **Layers** | Every copper layer is shown in 3D, inner layers included. Each one can be switched on, off or isolated. |
| **Separate layers** | A slider pulls the layers apart. The selected net is shown on each layer, with the vias that carry it from one to the next. |
| **Item data** | A floating panel lists the pins and nets of the component, where the net goes and the copper measurements. |
| **Search** | `Ctrl+F` finds a component or net by name or value. |
| **Read-only** | The board and schematic files are never changed. The program has no editing function. |

Board formats: **KiCad**, **Altium**, **Eagle/Fusion**, **ODB++** and **IPC-2581**.
Schematic formats: **KiCad 6 or later**, **Altium** and **Eagle**.

![4-layer board with the layers separated](docs/img/11-separadas.png)

The 4-layer images show [bitaxeUltra](https://github.com/skot/bitaxe) by Skot, published under CERN-OHL-S-2.0.

## Install on Windows

1. Download `BordAnalizer3D-Setup-x.y.z.zip` from the [releases page](../../releases/latest).
2. Extract the `.zip` and run the `.exe`. Administrator rights are not required.
3. Windows may warn that the publisher is unknown, because the installer is not digitally signed. Select **More info** and **Run anyway**.

## Documentation

The full documentation is in Portuguese: [user guide](docs/guia.md), [how it works](docs/como-funciona.md) and [development](docs/desenvolvimento.md). The program itself is available in Portuguese, English and German.

## Limits

- The program shows and measures. It does not check design rules and does not calculate current, temperature or impedance.
- Gerber is not accepted, because it does not identify components or nets.
- Blind and buried vias are drawn from one face to the other in the net highlight. The copper of each layer is always the copper from the file.

## Licence

[GPL-3.0](LICENSE). Third-party libraries keep their own licences, listed in [AVISOS-DE-TERCEIROS.md](AVISOS-DE-TERCEIROS.md).
