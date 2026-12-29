# Avisos de terceiros

O código do BordAnalizer3D é GPL-3.0. Estas partes de terceiros continuam com a licença de cada uma.

## No repositório

| Parte | Onde | Licença |
|---|---|---|
| [three.js](https://threejs.org) | Dentro de `bordanalizer/web/app.js` | MIT. Texto em `bordanalizer/web/LICENCA-three.txt` |
| [occt-import-js](https://github.com/kovacsv/occt-import-js) e [Open CASCADE](https://dev.opencascade.org) | `bordanalizer/web/occt-import-js.*` | LGPL-2.1, a segunda com exceção. Texto em `bordanalizer/web/occt-import-js.LICENCA.txt` |
| [Inter](https://rsms.me/inter/) | `bordanalizer/web/fontes/` | SIL OFL 1.1. Texto em `bordanalizer/web/fontes/OFL.txt` |
| Letras Hershey, via [Hershey-Fonts](https://pypi.org/project/Hershey-Fonts/) | `bordanalizer/letras.json` | MIT. Texto em `bordanalizer/LICENCA-letras.txt` |

## Instaladas pelo pip e levadas pelo instalador

| Biblioteca | Uso | Licença |
|---|---|---|
| Python | Linguagem | PSF |
| PySide6 e Qt, com Qt WebEngine (Chromium) | Janela e tela | LGPL-3.0. O Chromium reúne licenças próprias |
| shapely e GEOS | Geometria | BSD e LGPL-2.1 |
| numpy | Vetores | BSD |
| Pillow | Imagens inseridas no esquema | MIT-CMU |
| olefile | Leitura do Altium | BSD |

## Só no instalador

**Modelos 3D do KiCad** (`bordanalizer/pecas3d.zip`): bibliotecas do KiCad, © KiCad Community e autores, CC-BY-SA 4.0 com a exceção do KiCad, convertidas de STEP para o formato da tela. Alguns modelos têm licença própria, listada em `LICENCAS-KICAD.txt`, dentro do arquivo.

## Imagens de placas públicas

As imagens de 4 camadas da documentação mostram a [bitaxeUltra](https://github.com/skot/bitaxe), de Skot, publicada sob CERN-OHL-S-2.0. Os arquivos dessa placa não fazem parte deste repositório.
