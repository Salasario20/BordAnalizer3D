"""Geometria da placa: o cobre de cada rede em cada camada, já unido em áreas."""
from __future__ import annotations

import os
from collections import defaultdict
from concurrent.futures import ThreadPoolExecutor
from functools import cached_property

import numpy as np
import shapely
from shapely import make_valid
from shapely.geometry import MultiPolygon, Polygon
from shapely.ops import unary_union

_N = os.cpu_count() or 1
JUNTOS = min(8, _N - 1 if _N > 2 else _N)          # sobra um núcleo para a janela e o 3D


def poligonos(g):
    """Só a parte de área da geometria, como lista de Polygon."""
    if g.is_empty:
        return []
    if g.geom_type == "Polygon":
        return [g]
    if hasattr(g, "geoms"):
        return [p for x in g.geoms for p in poligonos(x)]
    return []


def _area(pontos, recortes=()):
    if len(pontos) < 3:
        return Polygon()
    # As malhas do KiCad vêm com os furos costurados por uma fenda; o buffer(0) refaz os furos.
    p = Polygon(pontos, [r for r in recortes if len(r) >= 3])
    if not p.is_valid:
        q = p.buffer(0)
        p = q if q.area > 0.98 * p.area else make_valid(p)
    return MultiPolygon(poligonos(p)) if not p.is_empty else Polygon()


def _areas(contornos):
    """O mesmo que `_area` para muitos contornos simples de uma vez. Só o que sai inválido passa pelo conserto."""
    saida = [Polygon()] * len(contornos)
    bons = [i for i, c in enumerate(contornos) if len(c) >= 3]
    if bons:
        n = [len(contornos[i]) for i in bons]
        ps = shapely.polygons(shapely.linearrings(np.array([q for i in bons for q in contornos[i]], float), indices=np.repeat(np.arange(len(bons)), n)))
        for i, p, ok in zip(bons, ps, shapely.is_valid(ps)):
            saida[i] = p if ok else _area(contornos[i])
    return saida


class Geo:
    def __init__(self, placa):
        self.placa = placa

    @cached_property
    def cobre(self):
        """{(camada, rede): MultiPolygon}"""
        partes = defaultdict(list)
        p = self.placa
        if p.trilhas:
            xy = np.array([((t.x1, t.y1), (t.x2, t.y2)) for t in p.trilhas], float)
            for t, a in zip(p.trilhas, shapely.buffer(shapely.linestrings(xy), np.array([max(t.largura, 0.02) / 2 for t in p.trilhas]), quad_segs=5)):
                partes[t.camada, t.rede].append(a)
        for d, a in zip(p.pads, _areas([d.contorno for d in p.pads])):
            partes[d.camada, d.rede].append(a)
        malhas = defaultdict(list)
        for m in p.malhas:
            malhas[m.camada, m.rede].append(m)
            partes[m.camada, m.rede]
        # a união roda fora do Python, então vale usar todos os núcleos; as redes maiores vão primeiro
        def juntar(k):
            return MultiPolygon(poligonos(unary_union(partes[k] + [_area(m.pontos, m.recortes) for m in malhas[k]])))
        ordem = sorted(partes, key=lambda k: -len(partes[k]) - sum(len(m.pontos) for m in malhas[k]))
        with ThreadPoolExecutor(JUNTOS) as ex:
            feito = dict(zip(ordem, ex.map(juntar, ordem)))
        return {k: feito[k] for k in partes}
