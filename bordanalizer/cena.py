"""Transforma a placa em formas simples (JSON) para o 3D, com todas as camadas de cobre. As alturas das peças são aproximadas."""
from __future__ import annotations

import math
import re

from shapely.geometry import MultiPolygon, Point, Polygon
from shapely.ops import unary_union

from .geometria import _area, poligonos
from .pecas import Catalogo

CHIP = {"0201": (0.6, 0.3), "0402": (1.0, 0.5), "0603": (1.6, 0.8), "0805": (2.0, 1.25), "1206": (3.2, 1.6), "1210": (3.2, 2.5),
        "1812": (4.5, 3.2), "2010": (5.0, 2.5), "2512": (6.3, 3.2)}
ALTURA_CHIP = {"resistor": 0.55, "capacitor": 1.2, "led": 0.9, "fusivel": 0.8, "indutor": 1.1, "diodo": 0.9}


def _f(v):
    return round(v, 3)


def _polis(g, tol=0.008):
    saida = []
    for p in poligonos(g.simplify(tol)):
        if p.area < 1e-4:
            continue
        saida.append([[c for x, y in r.coords[:-1] for c in (_f(x), _f(y))] for r in (p.exterior, *p.interiors)])
    return saida


def _corpo(p, tipo, pads):
    """(forma, largura, profundidade, altura, centro local x, y). None quando não há corpo."""
    e, c, s = p.encapsulamento, math.cos(math.radians(-p.rotacao)), math.sin(math.radians(-p.rotacao))

    def local(x, y):
        x, y = x - p.x, y - p.y
        return x * c - y * s, x * s + y * c

    if tipo in ("mecanica", "teste"):
        return None
    lp = [local(q.x, q.y) for q in pads]
    cx = cy = 0.0
    if lp:
        cx, cy = (min(x for x, _ in lp) + max(x for x, _ in lp)) / 2, (min(y for _, y in lp) + max(y for _, y in lp)) / 2
    m = re.search(r"(?<!\d)(0201|0402|0603|0805|1206|1210|1812|2010|2512)(?!\d)", e)
    if m and tipo in ALTURA_CHIP:
        w, d = CHIP[m.group(1)]
        return "led" if tipo == "led" else "chip", w, d, ALTURA_CHIP[tipo] * (0.6 if w < 1.7 else 1), cx, cy
    if re.search(r"SOT-?23|TSOT|SC-?70|SOT-?363", e, re.I):
        return "ci", 1.6, 2.9, 1.15, cx, cy
    if re.search(r"SOT-?223", e, re.I):
        return "ci", 3.5, 6.5, 1.6, cx, cy
    m = re.search(r"(\d+(?:\.\d+)?)x(\d+(?:\.\d+)?)mm", e)
    if m and re.search(r"QFP|QFN|SO|DFN|BGA|MSOP|Crystal|LGA", e, re.I):
        w, d = float(m.group(1)), float(m.group(2))
        if tipo == "cristal":
            return "cristal", w, d, 1.1, cx, cy
        return "ci", w, d, 0.9 if re.search("FN|LGA", e) else 1.4, cx, cy
    if len(p.contorno) >= 3:
        lc = [local(x, y) for x, y in p.contorno]
        x0, x1, y0, y1 = min(a for a, _ in lc), max(a for a, _ in lc), min(b for _, b in lc), max(b for _, b in lc)
    elif lp:
        x0, x1, y0, y1 = min(a for a, _ in lp) - .5, max(a for a, _ in lp) + .5, min(b for _, b in lp) - .5, max(b for _, b in lp) + .5
    else:
        return None
    w, d, ox, oy = max(x1 - x0, .4), max(y1 - y0, .4), (x0 + x1) / 2, (y0 + y1) / 2
    if tipo == "conector":
        if re.search(r"PinHeader", e, re.I):
            return "pinos", w, d, 2.54, ox, oy
        if re.search(r"USB", e, re.I):
            return "usb", w, d, 3.2, ox, oy
        if re.search(r"Phoenix|Terminal|Borne|MSTB|Screw|KF\d", e, re.I):
            return "borne", w, d, 8.6, ox, oy
        return "conector", w, d, 6.0, ox, oy
    if tipo == "chave":
        if re.search(r"DIP", e):
            return "dip", min(w, 6.8), d if d > 2 else 3.4, 2.6, ox, oy
        lado = min(w, d, 6.2)
        return "botao", lado, lado, 3.4, cx, cy
    if re.search(r"CP_Elec|CP_Radial|D(\d+\.?\d*)mm", e):
        return "cilindro", min(w, d), min(w, d), 6.0, ox, oy
    return "ci", w, d, {"cristal": 1.2, "transistor": 1.2}.get(tipo, 1.6), ox, oy


def _limites(pts):
    xs, ys = [x for x, _ in pts], [y for _, y in pts]
    return (min(xs) - 3, min(ys) - 3, max(xs) + 3, max(ys) + 3) if pts else None


def _dentro(q, lim):
    """Letreiro longe da placa é anotação do desenho: não aparece no 3D."""
    return lim is None or lim[0] <= q[0] <= lim[2] and lim[1] <= q[1] <= lim[3]


def profundidades(placa):
    """Distância de cada camada de cobre até a face de cima, em mm, pela pilha do arquivo. Sem pilha, divide por igual."""
    n, e = len(placa.cobres), placa.espessura
    acima, soma = [], 0.0
    for c in placa.camadas:
        if c.tipo == "cobre":
            acima.append(soma)
        soma += max(c.espessura or 0.0, 0.0)
    if n < 2:
        return [0.0] * n
    if len(acima) == n and acima[-1] > 0 and all(b - a > 1e-4 for a, b in zip(acima, acima[1:])):
        return [_f(a * e / acima[-1]) for a in acima]
    return [_f(e * i / (n - 1)) for i in range(n)]


def montar(placa, geo):
    cat = Catalogo(placa)
    furos_grandes = [Point(f.x, f.y).buffer(f.diametro / 2, quad_segs=8) for f in placa.furos if f.diametro >= 0.8]
    corte = unary_union(furos_grandes) if furos_grandes else Polygon()
    base = _area(placa.contorno).difference(corte)
    for r in placa.recortes:
        base = base.difference(_area(r))
    nomes = [c.nome for c in placa.cobres]
    n = len(nomes)
    cobre = []
    for (cam, rede), area in sorted(geo.cobre.items()):
        if cam not in nomes:
            continue
        i = nomes.index(cam)
        fora = i in (0, n - 1)
        polis = _polis(area.difference(corte), 0.008 if fora else 0.015)       # as camadas de dentro aceitam um contorno mais simples
        if polis:
            cobre.append(dict(rede=rede, ordem=i, polis=polis))
    pads = []
    vias = {(round(f.x, 2), round(f.y, 2)) for f in placa.furos if f.diametro < 0.8}
    for face, cam in (("topo", nomes[0]), ("base", nomes[-1])):
        areas = [_area(p.contorno) for p in placa.pads if p.camada == cam and (p.peca or (round(p.x, 2), round(p.y, 2)) not in vias)]
        g = MultiPolygon([q for a in areas for q in poligonos(a)]) if areas else Polygon()
        pads.append(dict(face=face, polis=_polis(unary_union(g).difference(corte))))
    pecas = []
    for ref, p in placa.pecas.items():
        meus = placa.pads_de(ref)
        c = _corpo(p, cat.tipo[ref], meus)
        if not c:
            continue
        forma, w, d, h, ox, oy = c
        r = math.radians(p.rotacao)
        vistos = {}
        for q in meus:
            vistos[_f(q.x), _f(q.y)] = [_f(q.x), _f(q.y), q.pino]
        pecas.append(dict(ref=ref, liga=any(p.pinos.values()), valor=p.valor, tipo=cat.tipo[ref], forma=forma, w=_f(w), d=_f(d), h=_f(h), rot=p.rotacao, lado=p.lado,
                          x=_f(p.x + ox * math.cos(r) - oy * math.sin(r)), y=_f(p.y + ox * math.sin(r) + oy * math.cos(r)), pads=list(vistos.values())))
    # a rede de cada via, para acender junto com a rede escolhida
    da_via = {(round(q.x, 2), round(q.y, 2)): q.rede for q in placa.pads if not q.peca and q.rede}
    furos = [[_f(f.x), _f(f.y), _f(f.diametro), f.rede or da_via.get((round(f.x, 2), round(f.y, 2)), "")] for f in placa.furos if f.diametro < 0.8 and f.tipo != "RASGO"]
    lim = _limites(placa.contorno)
    seri = [[lado, _f(larg), [c for x, y in pts for c in (_f(x), _f(y))]] for lado, larg, pts in placa.serigrafia if len(pts) >= 2 and any(_dentro(q, lim) for q in pts)]
    xs, ys = [a for a, _ in placa.contorno], [b for _, b in placa.contorno]
    return dict(centro=[_f((min(xs) + max(xs)) / 2), _f((min(ys) + max(ys)) / 2)], tamanho=[_f(max(xs) - min(xs)), _f(max(ys) - min(ys))],
                tinta=[dict(face=l, polis=[q for lado, pts in placa.tinta if lado == l for q in _polis(_area(pts), 0.01)]) for l in ("topo", "base")],
                espessura=placa.espessura, base=_polis(base), cobre=cobre, pads=pads, furos=furos, serigrafia=seri, pecas=pecas,
                camadas=[dict(nome=c, prof=z) for c, z in zip(nomes, profundidades(placa))])
