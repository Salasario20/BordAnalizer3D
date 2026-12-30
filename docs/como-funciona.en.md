# How it works

[Back to the start](../README.en.md) · [Português](como-funciona.md)

## Overview

```mermaid
flowchart LR
    subgraph Files["Project files (read-only)"]
        P["Board<br>KiCad, Altium, Eagle,<br>ODB++, IPC-2581"]
        S["Schematic<br>KiCad, Altium, Eagle"]
    end
    subgraph Rust["BordAnalizer3D.exe (Rust)"]
        L["Readers<br>abrir.rs and leitores/"]
        M["Common model<br>modelo.rs: Placa"]
        G["Copper<br>cobre.rs and geo.rs"]
        C["Scene<br>cena.rs: shapes for the 3D view"]
        D["Data<br>dados.rs: component and net"]
        E["Schematic<br>esquema/: drawing and link to the board"]
        O["Session and bridge<br>sessao.rs, ponte.rs"]
        H["Local server<br>servidor.rs, 127.0.0.1 only"]
        J["Native window<br>janela.rs: tao and wry"]
    end
    subgraph Screen["Screen (a page inside the window)"]
        A["app.js<br>selection, panels, search"]
        T["palco.js<br>3D per layer, three.js"]
        Q["esquema.js<br>2D canvas drawing"]
    end
    P --> L --> M --> G --> C --> O
    M --> D --> O
    S --> E --> O
    O <--> H
    H <-->|HTTP, with a key| A
    J -. shows .-> A
    A --> T
    A --> Q
```

Rust reads the files and prepares the data. The screen only draws and finds out where the click landed. There is no write path to the project files: every request the screen can make (`ponte.rs`) is a read.

The source code, its comments and the file names are in Portuguese. This table gives the map.

## The parts of the program

| File | What it does | Lines |
|---|---|---|
| `src/abrir.rs` ("open") | Detects the format from the file contents and calls the reader. Handles project `.zip` files, folders and KiCad or Altium project files | 380 |
| `src/leitores/kicad.rs` | KiCad 6+ board, including silkscreen text | 650 |
| `src/leitores/altium.rs` | Altium board (`.PcbDoc`), with internal planes and embedded 3D models | 940 |
| `src/leitores/eagle.rs` and `malhas.rs` | Eagle and Fusion board. Eagle does not store the plane fill: `malhas.rs` computes it | 710 |
| `src/leitores/odb.rs` | ODB++ as `.tgz`, `.zip` or folder, including the old `.Z` compressor | 1,040 |
| `src/leitores/ipc2581.rs` | IPC-2581, including negative planes | 475 |
| `src/esquema/` ("schematic") | KiCad, Altium and Eagle schematics, and the link to the board | 2,240 |
| `src/geo.rs` and `cobre.rs` ("copper") | Polygon union, difference, offset and simplification; copper per layer and net | 460 |
| `src/cena.rs` ("scene") | The shapes the screen draws in 3D, already as triangles | 400 |
| `src/dados.rs` ("data") | What the **Data** panel shows | 150 |
| `src/modelos.rs` | Picks the 3D model of each component | 320 |
| `src/sessao.rs` | The open board, saved options and recent files | 250 |
| `src/ponte.rs` ("bridge") and `servidor.rs` | The screen's requests and the server that answers them | 430 |
| `src/janela.rs` ("window") | The native window | 85 |
| `src/idioma.rs` and `idiomas/` | Texts in Portuguese, English, German and French | 130 |
| `tela/` ("screen") | The screen: `app.js`, `palco.js` (3D), `esquema.js`, `leitor.js` and `malha.js` (STEP models) | 940 |

## From the board to 3D

1. **Reading.** Each format has a reader that produces the same model (`Placa`): layers, tracks, pads, planes, holes, components and silkscreen, in millimetres, with Y pointing up.
2. **Copper union.** `cobre::unir` merges, for each layer and net pair, the tracks, pads and planes into areas. The union is done by the `i_overlay` library. Each pair is its own `rayon` task, which builds the shapes and runs the union; the largest pairs go first.
3. **Scene.** `cena::montar` cuts the holes (only those that touch each area), simplifies the outlines and **triangulates** everything in parallel, with the `earcut` library. The result is a binary file (`/tmp/cena.bin`): a JSON index with the components, the holes and the layers, followed by the position and index blocks of each mesh. The screen fetches the file once and the program drops it from memory.
4. **One mesh per layer.** `palco.js` computes no geometry: it creates views over the received blocks, with no copy, and hands them to the graphics card. Each copper layer is **one mesh**, not one per net, and a table records which range of triangles belongs to each net. With the board closed, the copper of the inner layers is not drawn, because the sheet above hides it.
5. **Insulating sheets.** Each copper layer carries a sheet of substrate as thick as the distance to the next layer. The sheet mesh is a single one, 1 mm tall, stretched for each layer. Stacked, the sheets rebuild the board. Pulled apart, they show each layer.
6. **Components in batches.** Every copy of the same shape with the same material goes out in one draw call (`InstancedMesh`). A component with no 3D model is made of stretched boxes, cylinders and discs, and a whole board uses three shapes. A real 3D model carries its colour in each vertex and has at most two meshes, plastic and metal; five hundred identical capacitors cost two calls. Each batch has a second draw for the components dimmed while something is selected.
7. **Names.** The component names of one face live in a single image and are drawn in one call, at a constant size on screen.

### Layer depth

`cena::profundidades` walks the stackup in the file and adds up the thicknesses above each copper layer. The result is scaled to the total board thickness. With no stackup in the file, the layers are spaced evenly.

### A click on the board

The click becomes a ray. The first object hit decides:

- **component**: selects the component;
- **copper**: the index of the triangle hit is looked up, by binary search, in the layer's range table, which gives the net;
- **insulating sheet**: nothing is selected, because it covers what is behind it.

For a net, the screen sends the point and the layer to the program. `dados::ponto_clicado` answers what is there: component pin, via, track with its width, or plane.

### Net highlight

The triangles of the net are copied from each visible layer into their own mesh, in the layer's colour. With the board assembled, the highlight of the inner layers is drawn through the board. With the layers apart, the real depth applies. The vias of the net are cylinders from one face to the other.

## From the schematic to the board

The schematic is linked to the board through its **connections**, not through net names:

1. Wires that touch form groups (a union-find structure, `Uniao` in `esquema/mod.rs`). Labels, power symbols, hierarchical pins and ports join groups.
2. Each group reaches component pins: pairs of reference and pin number.
3. For each pin, the board gives the net. The group takes the net with the most votes among the pins it reaches.

This works even when the net name on the board differs from the label in the schematic, as with unnamed nets (`Net-(U5-PF0)`).

The schematic is refused as "from another project" when fewer than half of the components with pins exist on the board, or when more than 30 % of the pins lead to nets that do not match.

In Altium, the schematic component is linked to the board component by the project's unique identifier, and repeated channels become separate sheets.

## The window and the screen

The screen is a page: `web/index.html`, `web/estilo.css` and `web/app.js` (the code in `tela/` plus three.js in a single file). These files live **inside the executable**.

On start, the program:

1. creates an HTTP server on `127.0.0.1`, on a free port chosen by the system;
2. draws a 32-character **key** for this run;
3. opens the native window (`tao`) with the system's browser component (`wry`: WebView2 on Windows, WebKit on Linux and macOS) pointed at that address.

| Address | Use |
|---|---|
| `GET /` and the page's files | The screen. The key is written inside `index.html` |
| `POST /api/pedir/<name>` | A request from the screen: `abrir` (open), `esquema`, `peca` (component), `rede` (net), `pecas_3d`, `guardar` (save options), `idioma` (language)… The answer is JSON |
| `GET /api/eventos?n=N` | Notices from the program to the screen. The query stays open until there is news: reading progress, a file dropped on the window, board or schematic saved again |
| `GET /tmp/<file>` | The 3D scene, the schematic and the model package prepared for the screen |
| `GET /step/<number>` | A STEP model the board asks for, for the screen to convert |

The `/api`, `/tmp` and `/step` addresses only answer callers that send the key in the `X-Bord` header, and only when the request arrives under the name `127.0.0.1` or `localhost`. A page from elsewhere, open in a browser on the same computer, does not know the key and cannot read the response that carries it.

**Why HTTP and not a direct link to the window?** Because the same screen then works in three situations without changing a line: inside the program's window, in an ordinary browser when WebView2 is missing, and in the headless browser the tests use to really click on the screen.

### Without WebView2

If the window cannot be created, the program opens the same address in the default browser and keeps serving. When the page is closed, the queries stop and the program exits after 45 seconds.

### Board saved again

Every 1.5 s the program compares the date and size of the board file and of the schematic files. When they change and then stay the same for two checks in a row (the source tool has finished writing), the screen is told and reloads, keeping the camera and the selection.

## 3D models

For each component, `modelos.rs` looks in this order:

1. the STEP file named in the project, in the project folder or in the installed KiCad;
2. in Altium, the STEP model embedded in the `.PcbDoc`;
3. the official KiCad library that ships with the program (`pecas3d.zip`, 6,600 models already converted);
4. for two-terminal resistors, capacitors, inductors, diodes and LEDs coming from another tool, the model of the size written in the package name (0402, 0603…).

A STEP file is converted by the screen, with OpenCascade compiled to WebAssembly, off the interface thread. The result is kept in `pecas3d/`, in the data folder, for the next run.

## Net measurements

| Measurement | How it is obtained |
|---|---|
| Length | Sum of `hypot(x2 - x1, y2 - y1)` over the net's track segments |
| Widths | The set of segment widths, rounded to 0.001 mm |
| Vias | Pads without a component on the net, counted by position |
| Copper plane | Area of the net's planes on the layer, with cut-outs subtracted |
| Role | GND from the net name. Supply from the name and by propagation through fuses and ferrites. Signal otherwise |

The tests check the length, the widths and the track count against the same numbers extracted from the `.kicad_pcb` file with a regular expression, a path independent of the program's reader.

## Measured times

Measured on a 2-core computer with `BordAnalizer3D --tempos FILE`: from the start of reading until the scene is ready for the screen. Best of three runs. Version 0.2 was measured with the same mode, added to its code.

| Board | Layers | Tracks | Version 0.2 | Version 0.3 | Peak memory, 0.2 | Peak memory, 0.3 |
|---|---|---|---|---|---|---|
| Sniffer-CAN | 2 | 301 | 0.035 s | 0.032 s | 17 MB | 16 MB |
| HackRF One | 4 | 3,817 | 0.57 s | 0.18 s | 76 MB | 54 MB |
| Jetson Nano baseboard | 8 | 16,020 | 0.95 s | 0.32 s | 314 MB | 60 MB |
| Jetson AGX Thor baseboard (85 MB file) | 10 | 47,627 | 4.1 s | 1.3 s | 958 MB | 186 MB |

In version 0.1, in Python, the 8-layer board took 3.4 s.

The screen, measured with the board open and still:

| Board | Draw calls per frame, 0.2 | 0.3 | Triangles per frame, 0.2 | 0.3 | Time for the screen to build the 3D, 0.2 | 0.3 |
|---|---|---|---|---|---|---|
| Sniffer-CAN | 124 | 46 | 42 thousand | 42 thousand | under 0.1 s | under 0.1 s |
| HackRF One | 838 | 34 | 348 thousand | 297 thousand | 0.32 s | under 0.1 s |
| Jetson Nano baseboard | 743 | 40 | 297 thousand | 186 thousand | 0.30 s | 0.05 s |
| Jetson AGX Thor baseboard | 2,204 | 46 | 1.08 million | 587 thousand | 2.4 s | 0.23 s |

Draw calls and triangles are counted by three.js itself and do not depend on the computer. The time of each frame depends on the graphics card and **was not measured on a real graphics card**: the tests run with software 3D rendering. Highlighting GND on every layer takes 12 ms on the 8-layer board and 37 ms on the 10-layer one.

### Where the gain of version 0.3 came from

| Change | Effect |
|---|---|
| The KiCad reader no longer copies each item of the file: the texts point into the file as read, and each `(xy x y)` becomes two numbers | Reading twice as fast, with a third of the memory |
| Only the small items of the top level stay parsed. Tracks, vias, planes and components are parsed in parallel, when used | Memory no longer grows with the size of the file |
| Only the holes that touch an area enter its cut, and the cut runs in parallel | Scene preparation 4 to 6 times faster |
| One task per layer and net pair in the copper union | The union now uses every core. Before, the list sorted by size left the weight on a single core |
| Triangulation in Rust, in parallel, and a binary scene | The screen builds the 3D in a tenth of the time |
| Components in instanced batches, names in one image, inner copper hidden while the board is closed | From hundreds or thousands of draw calls to about 40 |
| Screen files stored as gzip inside the executable and served compressed | Executable from 15 MB to 10 MB |

### Where the heavy work happens

| Part | Done in |
|---|---|
| Reading board and schematic files | Rust |
| Copper union, clearances and negative planes | Rust (`i_overlay`), in parallel |
| Linking the schematic to the board, and panel data | Rust |
| Hole cutting, simplification and triangulation | Rust (`i_overlay` and `earcut`), in parallel |
| Drawing | Graphics card, with the meshes delivered ready. The JavaScript only organises the scene |
| STEP model conversion | OpenCascade in WebAssembly, off the screen thread |

## Checked against the Python version

Version 0.1, in Python, was the reference. For each part, both versions read the same file and the results were compared field by field, with a tolerance only where the calculation method differs (merged copper area: 0.4 %):

| What was compared | Files | Result |
|---|---|---|
| Board as read (layers, tracks, pads, planes, holes, components, silkscreen) and merged copper | 18 KiCad and IPC-2581, 9 Eagle, 4 Altium, 6 ODB++ | Equal |
| Schematic linked to the board | 21 projects with a schematic | Equal. In one project, 9 measurements differ by 0.01 mm from rounding |
| 3D scene | 28 boards | Equal on 24. On 4, copper or silkscreen area differs by up to 1 %, from outline simplification |
| 3D model picked for each component | 28 boards | Equal |
| Component and net data, with clicks | 116 cases on 6 boards | Equal |

Truncated or corrupted files are refused with a message by both versions. For some of them the message differs, because the libraries that open compressed files stop at different points.

The comparison can be repeated with `tools/comparar_versoes.py`.

## File safety

- There is no write request. The only files the program writes are in its own data folder and in the system's temporary folder.
- The page has a restrictive content policy: it only loads what comes from the program itself.
- Every text coming from the board or the schematic enters the screen through `textContent` or is drawn on a canvas. No text from a file is interpreted as HTML.
- XML with entity definitions is refused. Compressed files have a size limit.
- A broken file does not bring the program down: the reading of each format is isolated, and the failure becomes a message.
- A test copies the project to a folder, opens the board and the schematic, builds the scene and checks that no project file changed or appeared.

## Known limits

| Limit | Reason |
|---|---|
| Blind and buried vias are shown face to face in the highlight | The `Furo` model does not record the via's start and end layers |
| Approximate height for components without a 3D model | The height is estimated from the type and the package |
| No Gerber and no repair-shop boardview | Gerber carries neither components nor nets. Boardview formats have no reader |
| KiCad 5 or earlier schematics | The old format has no reader |
| At most 200 schematic sheets | A guard against broken files |
| The time of each frame was not measured on a real graphics card | The tests run without a graphics card. The count of draw calls and triangles is exact; frames per second depend on the computer |
