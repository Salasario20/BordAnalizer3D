"""Compila nativo/ (Rust) para este computador e põe a biblioteca em bordanalizer/. Uso: python tools/compilar_nucleo.py

Serve para rodar pelo código em Windows, Linux ou macOS. O instalador usa tools/nativo.sh, que gera a DLL do Windows no Linux.
"""
import os
import shutil
import subprocess
import sys

RAIZ = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
sys.path.insert(0, RAIZ)
feito = {"win32": "nucleo.dll", "darwin": "libnucleo.dylib"}.get(sys.platform, "libnucleo.so")
if not shutil.which("cargo"):
    sys.exit("O Rust não está instalado. Instale por https://rustup.rs e rode de novo.")
subprocess.run(["cargo", "build", "--release"], cwd=os.path.join(RAIZ, "nativo"), check=True)
destino = os.path.join(RAIZ, "bordanalizer", "nucleo.dll" if sys.platform == "win32" else "libnucleo.so")
shutil.copyfile(os.path.join(RAIZ, "nativo", "target", "release", feito), destino)
print("Pronto:", os.path.relpath(destino))
