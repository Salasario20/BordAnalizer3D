#!/bin/sh
# Empacota a tela (three.js + código) num arquivo só. Uso: tools/tela.sh PASTA_COM_NODE_MODULES
set -e
cd "$(dirname "$0")/.."
NODE_PATH="$1/node_modules" "$1/node_modules/.bin/esbuild" bordanalizer/web/fonte/app.js --bundle --minify --format=iife --target=chrome120 --legal-comments=none --outfile=bordanalizer/web/app.js
