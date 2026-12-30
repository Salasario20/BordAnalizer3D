# Avisos de terceiros

O código do BordAnalizer3D é GPL-3.0. Estas partes de terceiros continuam com a licença de cada uma.

## No repositório

| Parte | Onde | Licença |
|---|---|---|
| [three.js](https://threejs.org) | Dentro de `web/app.js` | MIT. Texto em `web/LICENCA-three.txt` |
| [occt-import-js](https://github.com/kovacsv/occt-import-js) e [Open CASCADE](https://dev.opencascade.org) | `web/occt-import-js.*` | LGPL-2.1, a segunda com exceção. Texto em `web/occt-import-js.LICENCA.txt` |
| [Inter](https://rsms.me/inter/) | `web/fontes/` | SIL OFL 1.1. Texto em `web/fontes/OFL.txt` |
| Letras Hershey, via [Hershey-Fonts](https://pypi.org/project/Hershey-Fonts/) | `dados/letras.json` | MIT. Texto em `dados/LICENCA-letras.txt` |
| **Modelos 3D do KiCad** | `dados/pecas3d.zip` | Bibliotecas do KiCad, © KiCad Community e autores, CC-BY-SA 4.0 com a exceção do KiCad, convertidas de STEP para o formato da tela. Alguns modelos têm licença própria, listada em `LICENCAS-KICAD.txt`, dentro do arquivo |

## Bibliotecas do Rust, compiladas dentro do executável

Baixadas pelo `cargo` na compilação. A lista completa, com as versões, está em `Cargo.lock`.

| Biblioteca | Uso | Licença |
|---|---|---|
| [wry](https://github.com/tauri-apps/wry) e [tao](https://github.com/tauri-apps/tao) | Janela nativa com a tela dentro | MIT ou Apache-2.0 |
| [webview2-com](https://github.com/wravery/webview2-rs) | Ligação com o WebView2 do Windows | MIT |
| [rfd](https://github.com/PolyMeilex/rfd) | Janela de escolher arquivo | MIT |
| [i_overlay](https://github.com/iShape-Rust/iOverlay) | União, diferença e folga de polígonos | MIT ou Apache-2.0 |
| [rayon](https://github.com/rayon-rs/rayon) | Cálculo em paralelo | MIT ou Apache-2.0 |
| [roxmltree](https://github.com/RazrFalcon/roxmltree) | Leitura de XML (Eagle e IPC-2581) | MIT ou Apache-2.0 |
| [cfb](https://github.com/mdsteele/rust-cfb) | Leitura do arquivo composto do Altium | MIT |
| [zip](https://github.com/zip-rs/zip2), [tar](https://github.com/alexcrichton/tar-rs), [flate2](https://github.com/rust-lang/flate2-rs), [lzma-rs](https://github.com/gendx/lzma-rs) | Arquivos compactados (ODB++ e biblioteca de modelos) | MIT ou Apache-2.0 |
| [serde_json](https://github.com/serde-rs/json) | JSON | MIT ou Apache-2.0 |
| [regex](https://github.com/rust-lang/regex) e [fancy-regex](https://github.com/fancy-regex/fancy-regex) | Expressões regulares | MIT ou Apache-2.0, e MIT |
| [tiny_http](https://github.com/tiny-http/tiny-http) | Servidor local que atende a tela | MIT ou Apache-2.0 |
| [earcut](https://github.com/georust/earcut) | Triangulação das áreas de cobre para o 3D | MIT ou Apache-2.0 |
| [encoding_rs](https://github.com/hsivonen/encoding_rs) | Textos em Windows-1252 do Altium | MIT ou Apache-2.0, e BSD-3-Clause |
| [unicode-normalization](https://github.com/unicode-rs/unicode-normalization) | Comparação de nomes com acento | MIT ou Apache-2.0, e Unicode-3.0 |
| [sha2](https://github.com/RustCrypto/hashes), [base64](https://github.com/marshallpierce/rust-base64) | Chave dos modelos convertidos e imagens do esquema | MIT ou Apache-2.0 |

As demais bibliotecas trazidas por essas, cerca de 160 na compilação para Windows, usam MIT, Apache-2.0, Zlib, Unicode-3.0 ou Unlicense.

## Levados pelo instalador

| Parte | Licença |
|---|---|
| `WebView2Loader.dll`, da Microsoft, quando o executável é compilado com o MinGW | Licença do SDK do WebView2 (BSD de 3 cláusulas) |

O WebView2 em si faz parte do Windows e não é distribuído com o programa.

## Usado só nos testes

| Parte | Uso | Licença |
|---|---|---|
| [PySide6](https://doc.qt.io/qtforpython-6/) | Navegador sem monitor do teste da tela (`tools/prints.py`) | LGPL-3.0 |
| [esbuild](https://esbuild.github.io) | Empacota a tela em `web/app.js` | MIT |

## Imagens de placas públicas

As imagens de 4 camadas da documentação mostram a [bitaxeUltra](https://github.com/skot/bitaxe), de Skot, publicada sob CERN-OHL-S-2.0. Os arquivos dessa placa não fazem parte deste repositório. O tempo de abertura citado foi medido com a base do Jetson Nano, da [Antmicro](https://github.com/antmicro/jetson-nano-baseboard), que também não faz parte do repositório.
