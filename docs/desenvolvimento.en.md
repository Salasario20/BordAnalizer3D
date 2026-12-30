# Development

[Back to the start](../README.en.md) · [Português](desenvolvimento.md)

The source code, its comments, the file names and the commit messages are in Portuguese. [How it works](como-funciona.en.md) has a map of the files with their English meaning.

## Building and running

Requirement: current stable Rust ([rustup.rs](https://rustup.rs)). The project is built and tested with version 1.100.

| System | What else to install |
|---|---|
| Windows | Nothing. WebView2 is part of Windows 11 and of up-to-date Windows 10 |
| Linux (Debian, Ubuntu) | `sudo apt install libgtk-3-dev libwebkit2gtk-4.1-dev` |
| macOS | Nothing. The window uses the system WebKit. This platform builds but is not tested |

```sh
cargo run --release                                    # opens the program
cargo run --release -- testes/Sniffer-CAN.kicad_pcb    # opens it with a board
cargo run --release -- --autoteste                     # checks that the program is complete
```

`web/app.js` is already in the repository. It only needs to be generated again when something in `tela/` changes.

The 3D model library (`dados/pecas3d.zip`, 70 MB) is looked for next to the executable. When running through `cargo`, point to it:

```sh
BORD_PECAS3D=dados/pecas3d.zip cargo run --release -- testes/Sniffer-CAN.kicad_pcb
```

Without it the program works, and components with no model in the project are shown in simplified form.

## Layout

| Folder or file | Contents |
|---|---|
| `src/main.rs` | Program entry and the command-line modes |
| `src/abrir.rs` | Picks the reader from the file contents |
| `src/leitores/` | One board reader per format: `kicad.rs`, `altium.rs`, `eagle.rs`, `odb.rs`, `ipc2581.rs`. `malhas.rs` fills planes that the file stores empty |
| `src/modelo.rs` | Common board model |
| `src/geo.rs`, `src/cobre.rs` | Polygon operations and merged copper per layer and net |
| `src/cena.rs` | Shapes for the 3D view, with every layer |
| `src/dados.rs` | Component and net data for the panel |
| `src/esquema/` | Schematic readers (`kicad.rs`, `altium.rs`, `eagle.rs`) and the link to the board (`mod.rs`) |
| `src/modelos.rs` | 3D models of the components |
| `src/sessao.rs` | Open board, schematic and what is saved |
| `src/ponte.rs` | The screen's requests |
| `src/servidor.rs` | Local HTTP server that answers the screen |
| `src/janela.rs` | Native window (Cargo feature `janela`, on by default) |
| `src/idioma.rs`, `idiomas/` | Texts in Portuguese, English, German and French |
| `src/testes.rs` | Automated tests |
| `tela/` | Screen code: `app.js`, `palco.js`, `esquema.js`, `leitor.js`, `malha.js` |
| `web/` | What the screen loads, embedded in the executable: `index.html`, `estilo.css`, the generated `app.js`, fonts and the STEP reader |
| `dados/` | 3D model library, silkscreen letter shapes and the window icon |
| `testes/` | Test boards |
| `tools/` | Screen bundling, texts, screen test, installer and version comparison |

## Command-line modes

| Command | What it does |
|---|---|
| `BordAnalizer3D [FILE]` | Opens the window, with the board if given |
| `--servidor [--porta N] [--chave K] [--pasta DIR] [FILE]` | Opens no window: prints the address and serves the screen to a browser. Used by the screen test |
| `--pasta DIR` | Uses another data folder instead of `%APPDATA%\BordAnalizer3D` |
| `--autoteste` | Reads a minimal board, builds the 3D scene, checks the data, the screen files and the model library |
| `--resumo FILE` | Board summary, as JSON |
| `--despejar FILE [--sem-cobre]` | Everything the reader took from the file, summarised, and the copper area per layer and net |
| `--cena FILE` | The 3D scene the screen receives |
| `--esquema FILE [SCHEMATIC]` | The schematic already linked to the board |
| `--peca FILE REF` and `--rede FILE NET [X Y LAYER]` | What the **Data** panel shows |
| `--modelos FILE` | The 3D model picked for each component |
| `--trilhas FILE` | The tracks, with layer and net |
| `--tempos FILE` | The time of each stage of opening (reading, copper union, scene, triangulation), the peak memory and the largest area difference between the triangles and the outline. Used to measure optimisations |
| `--versao` | The version |

On Windows the executable is a "window" program, with no console. The output of these modes appears when redirected: `BordAnalizer3D.exe --resumo board.kicad_pcb > summary.json`.

With the `BORD_DEPURAR` variable set, the window accepts the embedded browser's developer tools (right click, **Inspect**).

## Tests

```sh
cargo test --release           # 38 tests, under 1 second once built
python tools/textos.py         # untranslated texts: must show 0 and 0 for the three languages
python tools/conferir_links.py # links and images in the documentation
```

The tests in `src/testes.rs` cover reading, the scene with inner layers, component and net data, the clicked point, the schematic, saved options, refused or truncated files, translations and the screen's requests. Net measurements are checked against numbers extracted from the file through a path independent of the reader.

On every push to GitHub, the workflow `.github/workflows/testes.yml` runs on Linux and Windows: the tests, the self-test, the command-line modes and **the real window**, which opens a board and only passes when the screen reports that it built the 43 components. Then, on Windows, it builds the installer, installs it into a test folder and runs the self-test of the installed program.

### Screen test

```sh
pip install PySide6
xvfb-run -a -s "-screen 0 1700x1000x24" python tools/prints.py [4_LAYER_BOARD]
```

`tools/prints.py` starts the program in `--servidor` mode, opens the screen in a headless browser and checks 30 behaviours: selection on both sides, clicks on real tracks of both faces and of an inner layer, panels, search, layers, reload when the board is saved again and the four languages. At the end it writes the images in `docs/img/`. PySide6 is used only here, as the test browser.

### Comparison with version 0.1

`tools/comparar_versoes.py` runs the Python version and this one on the same file and compares the result field by field. Instructions are at the top of the file. It is worth using when changing a reader: version 0.1 is still in the Git history (`8264bff`).

## Bundling the screen

Requirement: Node.js.

```sh
mkdir /tmp/t3 && cd /tmp/t3 && npm install three@0.188.0 esbuild@0.28.2
sh tools/tela.sh /tmp/t3          # writes web/app.js
```

The versions are in `tela/package.json`. After bundling, build again: the files in `web/` go into the executable at build time.

## Texts and languages

The Portuguese text is the key. In Rust, `t!("Texto com {0}", valor)` and `erro!("Mensagem com {0}", valor)`. On the screen, `tr('Texto')` or ``tr`Texto com ${valor}` ``. The fixed texts in `index.html` are translated on load.

After creating or changing a text, add the translation to `idiomas/en.json`, `de.json` and `fr.json`. `python tools/textos.py` lists what is missing and what is left over, and the test workflow fails if there is any.

Writing rules for the program's texts: technical terms, sentences starting with a capital, impersonal voice and messages that say what to do.

## Windows installer

### On GitHub

The test workflow builds `BordAnalizer3D-Setup-x.y.z.exe` and the `.zip` on every run and keeps them as an artifact for 30 days. To **publish** on the releases page:

1. Change `version` in `Cargo.toml` and write the version's entry in `CHANGELOG.md`.
2. Push with `[publicar]` in the commit message.

The workflow creates the tag `vX.Y.Z` and the release, with the text from `CHANGELOG.md` (`tools/notas.py`) and the two files. If the release already exists, nothing is published.

### On Linux

```sh
rustup target add x86_64-pc-windows-gnu
sudo apt install mingw-w64 nsis zip
sh tools/instalador.sh OUTPUT_FOLDER
```

The executable built with MinGW needs `WebView2Loader.dll` next to it. The script copies it from the `webview2-com-sys` crate. The executable built on Windows with the Microsoft compiler has that link inside it.

## Versions

The version follows `MAJOR.MINOR.PATCH` and lives in `Cargo.toml`. Each version has an entry in [CHANGELOG.md](../CHANGELOG.md).
