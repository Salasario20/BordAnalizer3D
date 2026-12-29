#!/bin/sh
# Monta o instalador do Windows a partir do Linux. Uso: tools/instalador.sh PASTA_DE_SAIDA
# Precisa de: rustup target add x86_64-pc-windows-gnu, do compilador mingw-w64 e do makensis.
# Também monta um .zip com os mesmos arquivos, para quem não quer instalar.
set -e
FONTE="$(cd "$(dirname "$0")/.." && pwd)"; mkdir -p "$1"; SAIDA="$(cd "$1" && pwd)"
VERSAO="$(sed -n 's/^version = "\(.*\)"/\1/p' "$FONTE/Cargo.toml" | head -1)"
[ -f "$FONTE/web/app.js" ] || { echo "Falta web/app.js: rode tools/tela.sh"; exit 1; }
[ -f "$FONTE/dados/pecas3d.zip" ] || { echo "Falta dados/pecas3d.zip (biblioteca de modelos 3D)"; exit 1; }
(cd "$FONTE" && cargo build --release --target x86_64-pc-windows-gnu)
EXE="$FONTE/target/x86_64-pc-windows-gnu/release/BordAnalizer3D.exe"
# o executável feito com o mingw procura esta DLL ao lado dele; ela vem com a biblioteca webview2-com-sys
DLL="$(ls "${CARGO_HOME:-$HOME/.cargo}"/registry/src/*/webview2-com-sys-*/x64/WebView2Loader.dll | tail -1)"
[ -f "$DLL" ] || { echo "WebView2Loader.dll não encontrada"; exit 1; }
export LANG=C.UTF-8 LC_ALL=C.UTF-8
P="$(mktemp -d)"
# o makensis do Linux aceita as barras do Windows nos caminhos quando elas vêm dentro do .nsi; aqui os caminhos são do Linux
sed 's|\${FONTE}\\web\\|${FONTE}/web/|g; s|\${FONTE}\\dados\\|${FONTE}/dados/|g; s|"\${FONTE}\\\([A-Za-z.-]*\)"|"${FONTE}/\1"|g; s|\${SAIDA}\\|${SAIDA}/|' "$FONTE/tools/instalador.nsi" > "$P/i.nsi"
makensis -V2 -DFONTE="$FONTE" -DEXE="$EXE" -DDLL="$DLL" -DSAIDA="$SAIDA" -DVERSAO="$VERSAO" "$P/i.nsi"
Z="$P/BordAnalizer3D-$VERSAO"; mkdir "$Z"
cp "$EXE" "$DLL" "$FONTE/dados/pecas3d.zip" "$FONTE/LICENSE" "$FONTE/AVISOS-DE-TERCEIROS.md" "$FONTE/README.md" "$FONTE/CHANGELOG.md" "$Z/"
rm -f "$SAIDA/BordAnalizer3D-$VERSAO-windows.zip"; (cd "$P" && zip -q -r "$SAIDA/BordAnalizer3D-$VERSAO-windows.zip" "BordAnalizer3D-$VERSAO")
rm -rf "$P"
ls -la "$SAIDA"
