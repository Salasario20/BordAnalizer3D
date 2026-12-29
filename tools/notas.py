"""Texto de uma versão, tirado do CHANGELOG.md, para a página de versões. Uso: python tools/notas.py 0.2.0"""
import os
import re
import sys

RAIZ = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")

with open(os.path.join(RAIZ, "CHANGELOG.md"), encoding="utf-8") as f:
    texto = f.read()
m = re.search(rf"^## {re.escape(sys.argv[1])}\b[^\n]*\n(.*?)(?=^## |\Z)", texto, re.S | re.M)
if not m:
    sys.exit(f"A versão {sys.argv[1]} não está no CHANGELOG.md.")
sys.stdout.reconfigure(encoding="utf-8")
print(m.group(1).strip())
print("\n**Instalar:** baixe `BordAnalizer3D-Setup-" + sys.argv[1] + ".exe` e execute. Não é necessário ser administrador. "
      "O `.zip` traz os mesmos arquivos para quem prefere não instalar.")
