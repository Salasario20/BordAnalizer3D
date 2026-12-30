# User guide

[Back to the start](../README.en.md) · [Português](guia.md) · [Deutsch](guia.de.md) · [Français](guia.fr.md)

The screenshots show the program in Portuguese. The names used in this guide are the ones of the English interface.

## Contents

1. [Opening a board](#1-opening-a-board)
2. [The screen](#2-the-screen)
3. [Selecting: component, pin and net](#3-selecting-component-pin-and-net)
4. [The Data panel](#4-the-data-panel)
5. [The Layers panel](#5-the-layers-panel)
6. [The schematic](#6-the-schematic)
7. [The board in 3D](#7-the-board-in-3d)
8. [Search](#8-search)
9. [Moving, collapsing and closing the panels](#9-moving-collapsing-and-closing-the-panels)
10. [Settings](#10-settings)
11. [Shortcuts](#11-shortcuts)
12. [Messages and what to do](#12-messages-and-what-to-do)
13. [Where the program keeps its data](#13-where-the-program-keeps-its-data)
14. [Performance](#14-performance)

## 1. Opening a board

![Start screen](img/01-inicio.png)

Choose **Open board**, or drag the file onto the window. `Ctrl+O` does the same.

| Source tool | Board file | Schematic read with it |
|---|---|---|
| KiCad 6 or later | `.kicad_pcb` or `.kicad_pro` | `.kicad_sch`, with its hierarchical sheets |
| Altium | `.PcbDoc` or `.PrjPcb` | The project's `.SchDoc` files |
| Eagle and Fusion | `.brd` | `.sch` |
| ODB++ | `.tgz`, `.tar`, `.gz`, `.zip`, or the folder dragged onto the window | The format has no schematic |
| IPC-2581 | `.xml` or `.cvg` | The format has no schematic |

The schematic is looked for in the board's folder, under the same name. If the name is different, use **Open schematic**: the choice is remembered for that board.

A schematic that does not belong to the board is refused. The program compares the components and pins of the two files: when most of them do not match, the schematic is not loaded and the message says why.

Files are opened **read-only**. When the board or the schematic is saved again in the source tool, the screen updates by itself and keeps the camera position.

## 2. The screen

![Board open, with the schematic on the left and the 3D view on the right](img/02-aberta.png)

| Part | Purpose |
|---|---|
| **Schematic** (left) | The schematic drawing, with zoom and pan |
| **Board in 3D** (right) | The board, with its layers, components and silkscreen |
| **Data** (floating panel) | Data of the selected item |
| **Layers** (floating panel) | Copper layers and display options |
| **Top bar** | Search, buttons that show or hide the schematic and the panels, settings and **Open board** |

The divider between the schematic and the board can be dragged. A double click on it splits the window in half.

When the board has no schematic, the 3D view takes the whole window. The **Schematic** button shows the schematic area, where the **Open schematic** button is.

## 3. Selecting: component, pin and net

A selection applies to both sides. The side you clicked on stays still. The other side goes to the item.

| Where you click | What is selected |
|---|---|
| Body or reference of a component in the schematic | The component |
| Wire, label or pin in the schematic | The net |
| Component on the board | The component |
| Track, pad, via or plane on the board | The net. The panel says what is at the clicked point and on which layer |
| A pin row in the **Data** panel | The pin, marked on both sides |
| Empty area, or `Esc` | Clears the selection |

![Component selected](img/03-componente.png)

With an item selected, the other components on the board become translucent, so the copper shows through.

## 4. The Data panel

### No selection

Shows the board size, the thickness, the copper layers, the number of components and nets, and the warnings from reading the file.

### Component

- Type, package, description, side, position and rotation. The position is the one shown in the source tool.
- **Pins**: number, name and net of each pin. The name comes from the board file or, when the board does not carry it, from the symbol in the schematic.

![Pin selected in the panel, marked in the schematic and on the board](img/04-pino.png)

Click the pin **row** to mark it in the schematic and on the board. Click the **net name** to select the net.

### Net

![Supply net selected](img/05-rede.png)

| Field | Meaning |
|---|---|
| Tag | **GND**, **Supply** or **Signal**. For a supply, the voltage shown is the one in the net name |
| Point selected on the board | Shown when the selection came from a click on the board: pin, via, track with its width, or copper plane, and the layer |
| Connected pins | Number of component pins on the net |
| Track length | Sum of the length of every track segment of the net |
| Track widths | All widths used |
| Vias | Number of vias on the net |
| Copper per layer | For each layer: number and length of tracks, widths, and the area of the copper planes |
| Where the net goes | Each connected component, with its pins. A click opens the component |

The **←** button goes back to the previous item. The history keeps the last 40 items.

## 5. The Layers panel

![Layers separated on a 4-layer board](img/11-separadas.png)

| Control | Effect |
|---|---|
| **Separate layers** | Moves the layers apart. At 0 % the board is assembled, at its real thickness |
| Checkbox of each layer | Shows or hides the copper of that layer and its insulating sheet |
| **Isolate** | Shows only that layer. A second click shows them all |
| **Show all** | Switches every layer on |
| **Components** | Component bodies |
| **Reference designators** | Names above the components |
| **Silkscreen** | Silkscreen drawing and text |
| **Solder mask** | When off, shows the bare copper of the faces and the substrate |
| **Substrate** | When off, leaves only the copper |
| **One colour per layer** | Paints each layer in its legend colour |
| **Mask colour** | Blue, green, black, red or white |

The position of each layer within the board thickness comes from the stackup in the file. When the file carries no stackup, the layers are spaced evenly.

Hiding the top layer also hides what sits on it: components, silkscreen and pads of that face. The same goes for the bottom layer.

### Following a net across the layers

1. Select the net.
2. Move **Separate layers**.

The net is shown on each layer in the layer's colour. The vias of the net are shown as cylinders from one face to the other.

![Bare copper with GND highlighted on every layer](img/14-cobre-nu.png)

### Looking at an inner layer

Choose **Isolate** on the layer and then **Top**. Clicking the copper works as on the faces.

![Inner layer isolated](img/13-camada-interna.png)

![One colour per layer](img/12-uma-cor-por-camada.png)

## 6. The schematic

| Action | How |
|---|---|
| Pan | Drag |
| Zoom | Mouse wheel, or `+` and `-` with the schematic in focus |
| Whole sheet | **Fit**, or `Home` |
| Change sheet | The list next to the file name. The dot **●** marks the sheets that contain the selection |
| Enter a hierarchical sheet | Click the sheet rectangle |

When the selection comes from the board, the schematic switches to the sheet where the item is and frames it.

## 7. The board in 3D

| Action | How |
|---|---|
| Rotate | Drag with the left button |
| Pan | Drag with the right button |
| Zoom | Mouse wheel |
| Ready-made views | **3D**, **Top**, **Bottom** |

Components are shown with their KiCad 3D model when the project names one. Models come from the project folder, from the installed KiCad or from the library that ships with the program. A component without a model is shown in simplified form, and the count is given in the bottom corner.

With panels open over the board, the image is centred in the free strip between them.

## 8. Search

![Search for "can"](img/06-busca.png)

`Ctrl+F` takes the cursor to the search box. The text is looked for in the reference and value of components and in the net names. `↑` and `↓` walk the list, `Enter` selects and `Esc` cancels.

## 9. Moving, collapsing and closing the panels

| Action | How |
|---|---|
| Move | Drag by the title bar |
| Resize | Drag the bottom right corner |
| Collapse | The **–** button, or a double click on the title bar |
| Close | The **×** button. The **Data** and **Layers** buttons in the top bar reopen them |

The position, size and state of each panel are remembered. **Settings > Return the panels to their default position** undoes the changes.

Selecting an item reopens the **Data** panel if it is closed.

## 10. Settings

![Settings](img/07-configuracoes.png)

| Option | Effect |
|---|---|
| Interface scale | From 60 % to 200 % |
| Language | Portuguese, English, German or French |
| Panels | Returns the panels to their default position |

![Screen in English](img/20-en.png)

## 11. Shortcuts

| Shortcut | Action |
|---|---|
| `Ctrl+O` | Open board |
| `Ctrl+F` | Search |
| `Esc` | Clears the selection, closes the settings window or cancels the search |
| `Ctrl` and `+`, `Ctrl` and `-`, `Ctrl` and `0` | Interface scale |
| `Ctrl` and mouse wheel | Interface scale |
| `+`, `-`, `Home`, arrows | Zoom, whole sheet and movement, with the schematic in focus |
| Arrows, with the divider in focus | Change the schematic width |

## 12. Messages and what to do

| Message | Cause and solution |
|---|---|
| Schematic not found next to the board | There is no schematic with the same name in the folder. Use **Schematic** and **Open schematic** |
| The schematic … does not match this board | The components and pins of the schematic do not match those of the board. Check that it is the file of the same project and revision |
| The schematic … is from KiCad 5 or earlier | Open the schematic in the current KiCad and save it |
| The copper planes are not filled | The file was saved without the fill. Fill it in the source tool (in KiCad, key `B`) and save |
| Gerber contains only the copper drawing | Gerber carries neither components nor nets. Open the board file, or export ODB++ or IPC-2581 |
| N components without a 3D model | The project names no model for those components, or the model file was not found. The shape shown is simplified |
| This computer did not provide 3D acceleration | The 3D view is unavailable. The schematic and the data keep working. Update the graphics driver |
| The program did not respond | The screen lost contact with the program. Close the window and open BordAnalizer3D again |
| The screen opened in the browser instead of its own window | WebView2 is missing on this Windows. The program works through the browser. To get its own window, install [WebView2](https://developer.microsoft.com/microsoft-edge/webview2/) |

If the program does not open, the file `registro.txt` in the data folder says why.

## 13. Where the program keeps its data

Folder `%APPDATA%\BordAnalizer3D` (on Linux, `~/.config/BordAnalizer3D`):

| File | Contents |
|---|---|
| `opcoes.json` | Language, scale, mask colour, divider and panels |
| `recentes.json` | The last 6 boards opened |
| `esquemas.json` | The schematic chosen by hand for each board |
| `pecas3d/` | 3D models already converted, to open faster next time |
| `registro.txt`, `registro-anterior.txt` | Messages from the last and the previous run, with the time each board took to open |
| `navegador/` | WebView2 data (temporary memory of the screen) |

No file is created or changed in the project folder.

## 14. Performance

From version 0.3 on, the program opens boards in about a third of the time of version 0.2 and uses far less memory. Nothing changes in how it is used.

### How long it takes

Measured on a 2-core computer, from reading the file until the board is ready for the screen:

| Board | Time | Memory |
|---|---|---|
| 2 layers, 301 tracks | 0.03 s | 16 MB |
| 4 layers, 3,817 tracks | 0.18 s | 54 MB |
| 8 layers, 16,020 tracks | 0.32 s | 60 MB |
| 10 layers, 47,627 tracks, 85 MB file | 1.3 s | 186 MB |

With more cores the time is shorter, because reading, the copper union and the 3D preparation run in parallel.

### How to see the time on your computer

Each board opened leaves a line in the file `registro.txt` in the data folder. The line is written in Portuguese:

```
[tela] placa aberta: 43 componentes, 2 camadas no 3D, esquema carregado; leitura 45 ms, cena 18 ms, tela 46 ms
```

| Part | What it measures |
|---|---|
| `leitura` | Reading the board file and merging the copper of each net |
| `cena` | Preparing the 3D: cutting the holes and splitting the copper into triangles |
| `tela` | Receiving the 3D and handing it to the graphics card |

The line before it, starting with `[tela] GPU`, tells which graphics card is in use.

### What the program does by itself

- **Identical components are drawn together.** A board with thousands of components costs the graphics card almost the same as one with dozens.
- **The copper of the inner layers is drawn only when it can be seen.** With the layers together it is covered. It appears when you use **Separate layers**, turn off **Substrate** or isolate a layer.
- **The resolution drops while moving** when the computer cannot keep the image smooth, and returns to normal when the board stops.
- **The 3D models come in after the board.** The board appears first with the components in simplified form. A STEP model is converted the first time and kept in `pecas3d/` for the next ones.

### If the image gets heavy

1. Bring the layers together (**Separate layers** at 0 %) and keep **Substrate** on: this is the situation with the least copper to draw.
2. Turn off **Components** in the **Layers** panel while examining the tracks.
3. Make the window smaller or collapse the schematic: fewer pixels to draw.
4. Check in `registro.txt` which graphics card the program is using. On a computer with two graphics cards, Windows lets you choose the high-performance one for the program in **Settings > System > Display > Graphics**.
