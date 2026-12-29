"""Preenche malha de cobre quando o arquivo só traz o contorno dela (Eagle, Fusion)."""
from __future__ import annotations

from collections import Counter

import shapely

from shapely import STRtree
from shapely.geometry import LineString, Polygon, box
from shapely.ops import unary_union

from .idioma import T
from .modelo import Malha


def preencher(contorno, recortes, trilhas, pads, furos, malhas, pedidos, borda=0.25):
    """pedidos: [(camada, rede, pontos, folga, ordem, largura mínima)]. Menor ordem ganha de quem vem depois.

    As ligações térmicas não são desenhadas: o pad da mesma rede encosta direto na malha.
    """
    placa = Polygon(contorno).buffer(0).buffer(-borda)
    for r in recortes:
        placa = placa.difference(Polygon(r).buffer(borda))
    por_camada = {}
    for t in trilhas:
        por_camada.setdefault(t.camada, []).append((t.rede, LineString([(t.x1, t.y1), (t.x2, t.y2)]).buffer(max(t.largura / 2, .01), quad_segs=3)))
    for p in pads:
        if len(p.contorno) > 2:
            por_camada.setdefault(p.camada, []).append((p.rede, Polygon(p.contorno).buffer(0)))
    for m in malhas:
        por_camada.setdefault(m.camada, []).append((m.rede, Polygon(m.pontos, [r for r in m.recortes if len(r) > 2]).buffer(0)))
    from shapely.geometry import Point
    soltos = [("", Point(f.x, f.y).buffer(f.diametro / 2)) for f in furos if f.tipo == "NONPLATED"]
    arvores = {c: (l + soltos, STRtree([g for _, g in l + soltos])) for c, l in por_camada.items()}
    novas, feitas = [], {}
    for cam, rede, pts, folga, _, larg in sorted(pedidos, key=lambda q: q[4]):
        a = Polygon(pts).buffer(0).buffer(larg / 2, join_style="mitre").intersection(placa)
        if a.is_empty:
            continue
        itens, arv = arvores.get(cam, ([], None))
        perto = [itens[i] for i in arv.query(box(*a.bounds).buffer(folga))] if arv is not None else []
        corta = [g.buffer(folga, quad_segs=3) for r, g in perto if r != rede or not r] + [g.buffer(folga, quad_segs=3) for r, g in feitas.get(cam, []) if r != rede]
        if corta:
            a = a.difference(unary_union(corta))
        k = max(larg / 2, 0.05)
        a = a.buffer(-k, quad_segs=3).buffer(k, quad_segs=3)            # tira filete mais fino que o traço da malha
        meus = [g for r, g in perto if r == rede and r]
        for q in getattr(a, "geoms", [a]):
            if q.geom_type != "Polygon" or q.area < 0.05 or not any(q.intersects(g) for g in meus):
                continue                                                 # ilha solta: o programa de origem também descarta
            q = q.simplify(0.01)
            novas.append(Malha(cam, rede, list(q.exterior.coords)[:-1], [list(i.coords)[:-1] for i in q.interiors]))
            feitas.setdefault(cam, []).append((rede, q))
    return novas


def dar_rede(placa):
    """Alguns programas exportam o plano interno sem dizer de que rede ele é. Quem conta é o furo: se ele encosta no cobre, é a mesma rede."""
    from .geometria import _area
    sem = {}
    for m in placa.malhas:
        if not m.rede and m.camada not in placa.negativas:
            sem.setdefault(m.camada, []).append(m)
    if not sem:
        return []
    furos = [(f.x, f.y, f.rede) for f in placa.furos if f.rede and f.tipo != "NONPLATED"]
    achadas = {}
    for camada, malhas in sem.items():
        pontos = list({*furos, *((p.x, p.y, p.rede) for p in placa.pads if p.camada == camada and p.rede)})
        if not pontos:
            continue
        geo = shapely.points([p[0] for p in pontos], [p[1] for p in pontos])
        for m in malhas:
            area = _area(m.pontos, m.recortes)
            if area.is_empty:
                continue
            shapely.prepare(area)
            votos = Counter(pontos[i][2] for i in shapely.contains(area, geo).nonzero()[0])
            if votos:
                rede, n = votos.most_common(1)[0]
                if n >= 0.8 * votos.total():
                    m.rede = rede
                    achadas.setdefault(camada, Counter())[rede] += area.area
    placa.__dict__.pop("_malhas_por_rede", None)
    return [T("O arquivo não informa a rede do cobre da camada {0}: a rede foi identificada pelos furos ligados a ela ({1}).", c, ', '.join(r for r, _ in v.most_common(3))) for c, v in achadas.items() if sum(v.values()) > 100]
