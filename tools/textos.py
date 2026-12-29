"""Todos os textos que o programa pode mostrar, em português, e quais faltam em cada idioma.

Uso: python tools/textos.py            lista o que falta traduzir e o que sobra em cada catálogo
     python tools/textos.py --todos    lista tudo
Sai com código 1 quando falta ou sobra algum texto.
"""
import glob
import json
import os
import re
import sys
from html import unescape

RAIZ = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
IDIOMAS = ("en", "de", "fr")
IGUAIS = re.compile(r"\{\d\}|\b(mm|mm²|nH|pF|mV|mA|mW|V|A|W|MHz|GHz|µm|C|K|Hz|FR4|GND|CI|USB|CAN|LED|OK|KiCad|Altium|PDF|m)\b")


def ler(*partes):
    with open(os.path.join(RAIZ, *partes), encoding="utf-8") as f:
        return f.read()


def sem_texto(t):
    """Só lacunas, unidades e siglas: igual em qualquer idioma."""
    return not any(c.isalpha() for c in IGUAIS.sub("", t))


def literal(s):
    """Texto de uma constante do Rust."""
    return re.sub(r"\\(.)", lambda m: {"n": "\n", "t": "\t"}.get(m.group(1), m.group(1)), s)


def do_rust():
    for arq in sorted(glob.glob(os.path.join(RAIZ, "src", "**", "*.rs"), recursive=True)):
        with open(arq, encoding="utf-8") as f:
            t = "\n".join(l for l in f.read().splitlines() if not l.lstrip().startswith("//"))
        yield from (literal(m) for m in re.findall(r'\b(?:t|erro)!\(\s*"((?:[^"\\]|\\.)*)"', t))


def das_tabelas():
    """Textos guardados em tabela e traduzidos na hora de mostrar."""
    yield from ("Esquemas", "Todos")
    pecas = ler("src", "pecas.rs")
    yield from re.findall(r'=> "([^"]+)"', pecas[pecas.index("pub fn nome_do_tipo"):pecas.index("}", pecas.index("pub fn nome_do_tipo"))])
    abrir = ler("src", "abrir.rs")
    yield from re.findall(r'\("([^"]+)", &\[', abrir[abrir.index("pub const FILTRO"):abrir.index("];", abrir.index("pub const FILTRO"))])
    yield re.search(r'pub const MENU: &str = "([^"]+)"', ler("src", "leitores", "ipc2581.rs")).group(1)


def da_tela():
    js = ler("tela", "app.js")
    yield from (m.replace("\\'", "'") for m in re.findall(r"tr\('((?:[^'\\]|\\.)*)'\)", js))
    yield from (m.replace("\\'", "'") for m in re.findall(r"const SEM_PROGRAMA = '((?:[^'\\]|\\.)*)'", js))
    for m in re.finditer(r"tr`", js):
        i, k, s = m.end(), 0, ""
        while js[i] != "`":
            if js[i:i + 2] == "${":
                fundo, i = 1, i + 2
                while fundo:
                    fundo += {"{": 1, "}": -1}.get(js[i], 0)
                    i += 1
                s, k = s + "{%d}" % k, k + 1
            else:
                s, i = s + js[i], i + 1
        yield s
    corpo = ler("web", "index.html").split("<body>")[1]
    yield from (unescape(t).strip() for t in re.findall(r">([^<>]+)<", corpo))
    yield from (unescape(t) for t in re.findall(r'(?:title|placeholder|aria-label)="([^"]+)"', corpo))


def todos():
    return [t for t in dict.fromkeys([*do_rust(), *das_tabelas(), *da_tela()]) if t and not sem_texto(t)]


def faltam(idioma):
    ja = json.loads(ler("idiomas", f"{idioma}.json"))
    usados = todos()
    return [t for t in usados if t not in ja], [t for t in ja if t not in set(usados)]


if __name__ == "__main__":
    if "--todos" in sys.argv:
        print(json.dumps(todos(), ensure_ascii=False, indent=0))
        sys.exit(0)
    ruim = 0
    for i in IDIOMAS:
        falta, sobra = faltam(i)
        ruim += len(falta) + len(sobra)
        print(f"{i}: {len(falta)} sem tradução, {len(sobra)} sem uso", *falta, *(f"(sem uso) {x}" for x in sobra), sep="\n  ")
    sys.exit(1 if ruim else 0)
