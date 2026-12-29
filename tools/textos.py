"""Todos os textos que o programa pode mostrar, em português, e quais faltam em cada idioma.

Uso: python tools/textos.py            lista o que falta traduzir
     python tools/textos.py --todos    lista tudo
"""
import ast
import glob
import json
import os
import re
import sys

RAIZ = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
sys.path.insert(0, RAIZ)


def do_python():
    for arq in sorted(glob.glob(os.path.join(RAIZ, "bordanalizer", "*.py"))):
        with open(arq, encoding="utf-8") as f:
            for n in ast.walk(ast.parse(f.read())):
                if isinstance(n, ast.Call) and getattr(n.func, "id", "") in ("T", "tr", "diz") and n.args:
                    for c in ([n.args[0]] if not isinstance(n.args[0], ast.IfExp) else [n.args[0].body, n.args[0].orelse]):
                        if isinstance(c, ast.Constant) and isinstance(c.value, str):
                            yield c.value


def das_tabelas():
    """Textos guardados em tabela e traduzidos na hora de mostrar."""
    from bordanalizer import abrir, ipc2581, pecas
    yield from ("Esquemas", "Placas", "Todos", ipc2581.MENU, abrir.DE_GERBER, "Componente")
    yield from pecas.NOMES.values()


def da_tela():
    from html import unescape
    web = os.path.join(RAIZ, "bordanalizer", "web")
    with open(os.path.join(web, "fonte", "app.js"), encoding="utf-8") as f:
        js = f.read()
    yield from (m.replace("\\'", "'") for m in re.findall(r"tr\('((?:[^'\\]|\\.)*)'\)", js))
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
    with open(os.path.join(web, "index.html"), encoding="utf-8") as f:
        corpo = f.read().split("<body>")[1]
    yield from (unescape(t).strip() for t in re.findall(r">([^<>]+)<", corpo))
    yield from (unescape(t) for t in re.findall(r'(?:title|placeholder|aria-label)="([^"]+)"', corpo))


def todos():
    from bordanalizer.idioma import sem_texto
    return [t for t in dict.fromkeys([*do_python(), *das_tabelas(), *da_tela()]) if t and not sem_texto(t)]


def faltam(idioma):
    with open(os.path.join(RAIZ, "bordanalizer", "idiomas", f"{idioma}.json"), encoding="utf-8") as f:
        ja = json.load(f)
    usados = todos()
    return [t for t in usados if t not in ja], [t for t in ja if t not in set(usados)]


if __name__ == "__main__":
    if "--todos" in sys.argv:
        print(json.dumps(todos(), ensure_ascii=False, indent=0))
    else:
        for i in ("en", "de"):
            falta, sobra = faltam(i)
            print(f"{i}: {len(falta)} sem tradução, {len(sobra)} sem uso", *falta, *(f"(sem uso) {x}" for x in sobra), sep="\n  ")
