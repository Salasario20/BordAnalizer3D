"""Textos em português, inglês e alemão.

O texto em português, com lacunas {0}, {1}…, é a chave do catálogo (`idiomas/en.json`, `idiomas/de.json`).
`T` devolve o texto no idioma atual e guarda junto a versão em português (`.pt`), que os testes usam para conferir.
"""
from __future__ import annotations

import json
import os
import re

IDIOMAS = {"pt": "Português", "en": "English", "de": "Deutsch"}
DA_IA = {"pt": "portugues do Brasil, com acentos", "en": "English (international technical English, decimal point)", "de": "Deutsch (formelle technische Sprache, Dezimalkomma)"}
HTML = {"pt": "pt-BR", "en": "en", "de": "de"}
_estado = {"atual": "pt"}
_catalogos = {"pt": {}}
faltando = set()            # textos sem tradução encontrados em uso; o teste exige que fique vazio


class Texto(str):
    """Texto no idioma atual que lembra o original em português e como foi montado."""

    def __new__(cls, texto, pt, modelo="", args=()):
        t = super().__new__(cls, texto)
        t.pt, t.modelo, t.args = str(pt), modelo, args
        return t

    def __add__(self, outro):
        return Texto(str(self) + str(outro), self.pt + pt(outro)) if isinstance(outro, str) else NotImplemented

    def __radd__(self, outro):
        return Texto(str(outro) + str(self), pt(outro) + self.pt) if isinstance(outro, str) else NotImplemented

    def __reduce__(self):
        return Texto, (str(self), self.pt, self.modelo, self.args)


def pt(t):
    """A versão em português de qualquer texto do programa."""
    return getattr(t, "pt", t)


def atual():
    return _estado["atual"]


def escolher(idioma):
    _estado["atual"] = idioma if idioma in IDIOMAS else "pt"
    catalogo()


def do_sistema():
    """Idioma do Windows, quando é um dos três; senão inglês."""
    try:
        from PySide6.QtCore import QLocale
        nome = QLocale.system().name()[:2].lower()
    except ImportError:
        nome = "pt"
    return nome if nome in IDIOMAS else "en"


def catalogo(idioma=None):
    i = idioma or atual()
    if i not in _catalogos:
        with open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "idiomas", f"{i}.json"), encoding="utf-8") as f:
            _catalogos[i] = json.load(f)
    return _catalogos[i]


# só lacunas, unidades e siglas: igual em qualquer idioma
_UNIDADES = re.compile(r"\{\d\}|\b(mm|mm²|nH|pF|mV|mA|mW|V|A|W|MHz|GHz|µm|C|K|Hz|FR4|GND|CI|USB|CAN|LED|OK|KiCad|Altium|PDF|m)\b")


def sem_texto(t):
    return not re.search(r"[A-Za-zÀ-ú]", _UNIDADES.sub("", t))


def _encher(modelo, args):
    return re.sub(r"\{(\d)\}", lambda m: str(args[int(m[1])]), modelo) if args else modelo


def T(modelo, *args):
    """Texto no idioma atual. As lacunas recebem os argumentos já como texto."""
    original = _encher(modelo, [pt(a) for a in args])
    if atual() == "pt" or not modelo:
        return Texto(original, original, modelo, args)
    m = catalogo().get(modelo)
    if m is None:
        if not sem_texto(modelo):
            faltando.add(modelo)
        m = modelo
    return Texto(_encher(m, args), original, modelo, args)


def numero(v, casas=1):
    s = f"{v:.{casas}f}"
    if "." in s:
        s = s.rstrip("0").rstrip(".")
    com_virgula = s.replace(".", ",")
    return Texto(s if atual() == "en" else com_virgula, com_virgula)
