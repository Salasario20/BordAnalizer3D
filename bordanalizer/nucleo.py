"""Ponte com a biblioteca em Rust (pasta nativo/), que lê o texto dos arquivos do KiCad muito mais rápido que o Python."""
from __future__ import annotations

import ctypes as C
import json
import os
import sys

ARQUIVO = "nucleo.dll" if sys.platform == "win32" else "libnucleo.dylib" if sys.platform == "darwin" else "libnucleo.so"


def _carregar():
    arq = os.path.join(os.path.dirname(os.path.abspath(__file__)), ARQUIVO)
    try:
        lib = C.CDLL(arq)
    except OSError as e:
        raise RuntimeError(f"A biblioteca {ARQUIVO} não abriu ({e}). Instale o programa novamente ou libere o arquivo no antivírus.") from None
    lib.arvore.restype, lib.arvore.argtypes = C.c_void_p, [C.c_char_p, C.c_size_t, C.POINTER(C.c_size_t), C.POINTER(C.c_int32)]
    lib.texto_fim.restype, lib.texto_fim.argtypes = None, [C.c_void_p, C.c_size_t]
    return lib


_lib = _carregar()


def arvore(texto):
    """Texto do KiCad (parênteses aninhados) como listas dentro de listas."""
    b = texto.encode("utf-8", "replace")
    n, erro = C.c_size_t(), C.c_int32()
    p = _lib.arvore(b, len(b), C.byref(n), C.byref(erro))
    if not p:
        raise ValueError("parêntese sobrando" if erro.value == 1 else "arquivo cortado no meio")
    try:
        return json.loads(C.string_at(p, n.value))[0]
    finally:
        _lib.texto_fim(p, n.value)
