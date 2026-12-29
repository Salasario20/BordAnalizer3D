#!/bin/sh
# Monta o instalador do Windows. Uso: tools/instalador.sh PASTA/runtime PASTA_DE_SAIDA
# O runtime é uma pasta com o Python do Windows e as bibliotecas de requirements.txt já instaladas.
set -e
FONTE="$(cd "$(dirname "$0")/.." && pwd)"; RUNTIME="$(cd "$1" && pwd)"; mkdir -p "$2"; SAIDA="$(cd "$2" && pwd)"
VERSAO="$(sed -n 's/^VERSAO = "\(.*\)"/\1/p' "$FONTE/bordanalizer/__init__.py")"
[ -f "$FONTE/bordanalizer/nucleo.dll" ] || { echo "Falta bordanalizer/nucleo.dll: rode tools/nativo.sh"; exit 1; }
[ -f "$FONTE/bordanalizer/web/app.js" ] || { echo "Falta bordanalizer/web/app.js: rode tools/tela.sh"; exit 1; }
PALCO="$(mktemp -d)"; mkdir "$PALCO/app"; export LANG=C.UTF-8 LC_ALL=C.UTF-8
(cd "$FONTE" && tar cf - --exclude=__pycache__ --exclude=web/fonte --exclude=libnucleo.so main.py bordanalizer README.md CHANGELOG.md LICENSE AVISOS-DE-TERCEIROS.md) | tar xf - -C "$PALCO/app"
makensis -V2 -DPALCO="$PALCO" -DFONTE="$FONTE" "$FONTE/tools/abridor.nsi"
makensis -V2 -DPALCO="$PALCO" -DFONTE="$FONTE" -DRUNTIME="$RUNTIME" -DSAIDA="$SAIDA" -DVERSAO="$VERSAO" "$FONTE/tools/instalador.nsi"
echo fim
