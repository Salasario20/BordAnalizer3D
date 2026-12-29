"""Confere se todo link e toda imagem dos .md do projeto existem, inclusive as âncoras. Uso: python tools/conferir_links.py"""
import os
import re
import sys
import urllib.parse

RAIZ = os.path.abspath(os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))


def ancoras(arq):
    with open(arq, encoding="utf-8") as f:
        t = re.sub(r"```.*?```", "", f.read(), flags=re.S)
    return {re.sub(r"[^\w\- ]", "", re.sub(r"[*`]", "", h).strip().lower()).replace(" ", "-") for h in re.findall(r"^#+ (.+)$", t, re.M)}


ruins, total = [], 0
for pasta, dirs, nomes in os.walk(RAIZ):
    dirs[:] = [d for d in dirs if d not in (".git", "node_modules", "target")]
    for n in nomes:
        if n.endswith(".md"):
            arq = os.path.join(pasta, n)
            with open(arq, encoding="utf-8") as f:
                t = re.sub(r"```.*?```", "", f.read(), flags=re.S)
            for alvo in re.findall(r"\]\(([^)\s]+)\)", t):
                if re.match(r"[a-z]+:", alvo) or alvo.startswith("../../"):       # endereço de fora, ou página do GitHub acima do repositório
                    continue
                total += 1
                cam, _, anc = urllib.parse.unquote(alvo).partition("#")
                dest = os.path.normpath(os.path.join(pasta, cam)) if cam else arq
                if not os.path.exists(dest) or anc and anc not in ancoras(dest):
                    ruins.append(f"{os.path.relpath(arq, RAIZ)}: {alvo}")
print(f"{total} links conferidos, {len(ruins)} com problema", *ruins, sep="\n")
sys.exit(bool(ruins))
