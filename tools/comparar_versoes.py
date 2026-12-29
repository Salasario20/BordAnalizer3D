"""Compara o que esta versão (Rust) e a versão 0.1 (Python) entregam para o mesmo arquivo.

Foi assim que cada parte reescrita em Rust foi conferida antes de substituir a anterior.

Preparação, uma vez:
    git worktree add ../bord-0.1 8264bff        # o código da versão 0.1, que está no histórico
    pip install -r ../bord-0.1/requirements.txt
    python ../bord-0.1/tools/compilar_nucleo.py
    cargo build --release

Uso:
    python tools/comparar_versoes.py ../bord-0.1 placa    ARQUIVO...
    python tools/comparar_versoes.py ../bord-0.1 esquema  ARQUIVO...
    python tools/comparar_versoes.py ../bord-0.1 cena     ARQUIVO...
    python tools/comparar_versoes.py ../bord-0.1 resumo   ARQUIVO...
    python tools/comparar_versoes.py ../bord-0.1 modelos  ARQUIVO...
    python tools/comparar_versoes.py ../bord-0.1 peca     ARQUIVO REFERENCIA
    python tools/comparar_versoes.py ../bord-0.1 rede     ARQUIVO REDE [X Y CAMADA]

"placa" compara tudo o que o leitor tira do arquivo e a área de cobre unida por camada e rede.
Sai com código 1 quando há diferença. O executável é o de target/release, ou o da variável BORD_EXE.
"""
import json
import os
import subprocess
import sys

RAIZ = os.path.abspath(os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
EXE = os.environ.get("BORD_EXE") or os.path.join(RAIZ, "target", "release", "BordAnalizer3D.exe" if os.name == "nt" else "BordAnalizer3D")

# O que a versão em Python responde, no mesmo formato dos modos de conferência do executável.
DO_PYTHON = r'''
import sys, json, math, tempfile
from bordanalizer.sessao import Sessao, ErroDeLeitura
from bordanalizer.abrir import abrir_placa
from bordanalizer.geometria import Geo
from bordanalizer.modelos import Modelos
from bordanalizer import cena, idioma
idioma.escolher("pt")

def r(v, c):
    x = round(v * 10 ** c) / 10 ** c
    return 0.0 if x == 0 else x

def area(p):
    return abs(sum(p[i][0] * p[(i + 1) % len(p)][1] - p[(i + 1) % len(p)][0] * p[i][1] for i in range(len(p)))) / 2 if len(p) >= 3 else 0.0

def placa(p):
    por_rede, por_camada, malhas, furos = {}, {}, {}, {}
    for t in p.trilhas:
        c = math.hypot(t.x2 - t.x1, t.y2 - t.y1)
        e = por_rede.setdefault(t.rede, [0, 0, 0]); e[0] += 1; e[1] += c
        e = por_camada.setdefault(t.camada, [0, 0, 0, 0]); e[0] += c; e[1] += t.largura
    for d in p.pads:
        por_rede.setdefault(d.rede, [0, 0, 0])[2] += 1
        e = por_camada.setdefault(d.camada, [0, 0, 0, 0]); e[2] += d.x + d.y; e[3] += area(d.contorno)
    for m in p.malhas:
        e = malhas.setdefault(f"{m.camada}|{m.rede}", [0, 0]); e[0] += 1; e[1] += area(m.pontos) - sum(area(x) for x in m.recortes)
    for f in p.furos:
        e = furos.setdefault(f.tipo, [0, 0]); e[0] += 1; e[1] += f.diametro
    pecas = {ref: [q.valor, q.encapsulamento, q.descricao, r(q.x, 3), r(q.y, 3), r(q.rotacao, 2), q.lado, dict(sorted(q.pinos.items())), q.montada, len(q.modelos), dict(sorted(q.nomes_pinos.items())), q.origem, r(area(q.contorno), 2)] for ref, q in p.pecas.items()}
    seri = sum(sum(math.hypot(b[0] - a[0], b[1] - a[1]) for a, b in zip(pts, pts[1:])) for _, _, pts in p.serigrafia)
    return dict(nome=p.nome, espessura=r(p.espessura, 4), camadas=[[c.nome, c.tipo, r(c.espessura, 4), None if c.er is None else r(c.er, 3), c.material] for c in p.camadas],
                contorno=[len(p.contorno), r(area(p.contorno), 1)], recortes=[len(p.recortes), r(sum(area(x) for x in p.recortes), 1)],
                n=[len(p.trilhas), len(p.pads), len(p.malhas), len(p.furos), len(p.pecas), len(p.serigrafia), len(p.tinta)], redes=p.redes,
                por_rede={k: [v[0], r(v[1], 2), v[2]] for k, v in sorted(por_rede.items())}, por_camada={k: [r(v[0], 1), r(v[1], 1), r(v[2], 0), r(v[3], 1)] for k, v in sorted(por_camada.items())},
                malhas={k: [v[0], r(v[1], 1)] for k, v in sorted(malhas.items())}, furos={k: [v[0], r(v[1], 2)] for k, v in sorted(furos.items())}, pecas=dict(sorted(pecas.items())),
                serigrafia=r(seri, 0), tinta=r(sum(area(pts) for _, pts in p.tinta), 1), avisos=[str(a) for a in p.avisos], negativas=sorted(p.negativas), y_invertido=p.y_invertido,
                cobre={f"{c}|{n}": [len(getattr(a, "geoms", [a])) if not a.is_empty else 0, r(a.area, 1)] for (c, n), a in sorted(Geo(p).cobre.items())})

modo, arq, resto = sys.argv[1], sys.argv[2], sys.argv[3:]
try:
    if modo == "placa":
        v = placa(abrir_placa(arq, tempfile.mkdtemp()))
    else:
        s = Sessao(tempfile.mkdtemp()); s.abrir(arq)
        if modo == "esquema": v = s.esquema(resto[0] if resto else "")
        elif modo == "cena": v = cena.montar(s.placa, s.geo)
        elif modo == "peca": v = s.peca(resto[0])
        elif modo == "rede": v = s.rede(resto[0], *((float(resto[1]), float(resto[2]), resto[3]) if len(resto) > 3 else ()))
        elif modo == "resumo": v = s.resumo()
        elif modo == "modelos":
            d = Modelos(s.pasta, s.tmp.name, kicads=[]).preparar(s.placa)
            v = dict(prontos=d["prontos"], converter=[c["id"] for c in d["converter"]], usos=d["usos"])
    print(json.dumps(v, ensure_ascii=False, default=str))
except ErroDeLeitura as e:
    print(json.dumps(dict(erro=str(e)), ensure_ascii=False))
'''


def area(r):
    n = len(r) // 2
    return abs(sum(r[2 * i] * r[2 * ((i + 1) % n) + 1] - r[2 * ((i + 1) % n)] * r[2 * i + 1] for i in range(n))) / 2


def polis(lista):
    """Quantidade de polígonos e área total: o que interessa comparar de um desenho."""
    return [len(lista), round(sum(area(p[0]) - sum(area(f) for f in p[1:]) for p in lista), 1)]


def resumir_cena(c):
    if "erro" in c:
        return c
    c = dict(c)
    c["base"] = polis(c["base"])
    c["cobre"] = {f"{x['ordem']}|{x['rede']}": polis(x["polis"]) for x in c["cobre"]}
    c["pads"] = {x["face"]: polis(x["polis"]) for x in c["pads"]}
    c["tinta"] = {x["face"]: polis(x["polis"]) for x in c["tinta"]}
    c["serigrafia"] = [len(c["serigrafia"]), sum(len(s[2]) for s in c["serigrafia"])]
    c["pecas"] = {p["ref"]: p for p in c["pecas"]}
    return c


def tolerancia(modo, onde, v):
    if modo == "placa":
        if "/cobre/" in onde:
            return max(0.25, abs(v) * 0.004) if onde.endswith("[1]") else 1e9
        if "/malhas/" in onde:
            return max(0.15, abs(v) * 0.003)
        if "/por_camada/" in onde:
            return max(0.15, abs(v) * 0.002)
        if onde.startswith(("/serigrafia", "/tinta", "/contorno", "/recortes")):
            return max(1.0, abs(v) * 0.01)
        return 0.011
    if modo == "cena" and (onde.startswith(("/cobre/", "/pads/", "/tinta/", "/base"))):
        return 1e9 if onde.endswith("[0]") else max(0.3, abs(v) * 0.006)
    return 0.0021


def diferencas(a, b, onde, saida, modo):
    if isinstance(a, dict) and isinstance(b, dict):
        for k in sorted(set(a) | set(b)):
            if k not in a:
                saida.append(f"{onde}/{k}: só no Rust = {str(b[k])[:90]}")
            elif k not in b:
                saida.append(f"{onde}/{k}: só no Python = {str(a[k])[:90]}")
            else:
                diferencas(a[k], b[k], f"{onde}/{k}", saida, modo)
    elif isinstance(a, list) and isinstance(b, list):
        if len(a) != len(b):
            saida.append(f"{onde}: tamanhos {len(a)} e {len(b)}: {str(a)[:80]} | {str(b)[:80]}")
        else:
            for i, (x, y) in enumerate(zip(a, b)):
                diferencas(x, y, f"{onde}[{i}]", saida, modo)
    elif isinstance(a, (int, float)) and isinstance(b, (int, float)) and not isinstance(a, bool) and not isinstance(b, bool):
        if abs(a - b) > tolerancia(modo, onde, a):
            saida.append(f"{onde}: {a} | {b}")
    elif a != b:
        saida.append(f"{onde}: {str(a)[:100]} | {str(b)[:100]}")


def rodar(comando, **mais):
    p = subprocess.run(comando, capture_output=True, text=True, encoding="utf-8", **mais)
    try:
        return json.loads(p.stdout.strip().splitlines()[-1])
    except (ValueError, IndexError):
        return {"erro": "não rodou: " + (p.stderr or p.stdout)[-300:]}


def comparar(antiga, modo, arquivo, resto):
    py = rodar([sys.executable, "-c", DO_PYTHON, modo, arquivo, *resto], env={**os.environ, "PYTHONPATH": antiga})
    rs = rodar([EXE, "--despejar" if modo == "placa" else f"--{modo}", arquivo, *resto])
    if modo == "cena":
        py, rs = resumir_cena(py), resumir_cena(rs)
    saida = []
    diferencas(py, rs, "", saida, modo)
    erro = f"[as duas recusam: {py['erro'][:60]}]" if isinstance(py, dict) and "erro" in py and not saida else ""
    print("IGUAL  " if not saida else f"DIFERE ({len(saida)})", modo, os.path.basename(os.path.normpath(arquivo)), *resto, erro)
    for linha in saida[:14]:
        print("    ", linha)
    return not saida


if __name__ == "__main__":
    if len(sys.argv) < 4:
        sys.exit(__doc__)
    antiga, modo, args = os.path.abspath(sys.argv[1]), sys.argv[2], sys.argv[3:]
    if modo in ("peca", "rede"):
        certo = comparar(antiga, modo, args[0], args[1:])
    else:
        certo = all([comparar(antiga, modo, a, []) for a in args])
    sys.exit(0 if certo else 1)
