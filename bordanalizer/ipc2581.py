"""Leitor do IPC-2581 (KiCad, Altium, Allegro e outros). Abre o arquivo só para leitura."""
from __future__ import annotations

import math
import os
import re
import xml.etree.ElementTree as ET
from collections import Counter

from .idioma import T
from .modelo import Camada, Furo, Malha, Pad, Peca, Placa, Trilha
from .pecas import eh_gnd

TAMANHO_MAX = 300 * 1024 * 1024
UNIDADES = {"MILLIMETER": 1.0, "INCH": 25.4, "MICRON": 0.001}
MENU = "No KiCad: Arquivo > Saídas de fabricação > IPC-2581."


class ErroDeLeitura(Exception):
    """Mensagem pronta para mostrar a quem usa o programa."""


def ler(caminho) -> Placa:
    caminho = os.fspath(caminho)
    nome = os.path.basename(caminho)
    if not os.path.isfile(caminho):
        raise ErroDeLeitura(T("O arquivo {0} não foi encontrado.", nome))
    if os.path.getsize(caminho) > TAMANHO_MAX:
        raise ErroDeLeitura(T("O arquivo {0} tem mais de 300 MB e excede o tamanho suportado.", nome))
    with open(caminho, "rb") as f:
        bruto = f.read()
    if nome.lower().endswith(".kicad_pcb") or bruto[:11] == b"(kicad_pcb ":
        raise ErroDeLeitura(T("{0} é o projeto do KiCad. Exporte a placa em IPC-2581 e abra o .xml. {1}", nome, T(MENU)))
    if bruto[:2] == b"PK":
        raise ErroDeLeitura(T("{0} está compactado. Extraia o .xml e abra esse arquivo.", nome))
    if b"<!ENTITY" in bruto:
        raise ErroDeLeitura(T("{0} tem definições de entidade XML, que um IPC-2581 não utiliza. O arquivo foi recusado por segurança.", nome))
    try:
        raiz = ET.fromstring(bruto)
    except ET.ParseError as e:
        if bruto.lstrip()[:1] != b"<":
            raise ErroDeLeitura(T("{0} não é um IPC-2581 (parece Gerber ou outro formato). {1}", nome, T(MENU))) from e
        raise ErroDeLeitura(T("{0} está incompleto ou corrompido. Exporte novamente. {1}", nome, T(MENU))) from e
    for e in raiz.iter():
        if isinstance(e.tag, str):
            e.tag = e.tag.rsplit("}", 1)[-1]
    if raiz.tag != "IPC-2581":
        raise ErroDeLeitura(T("{0} é um XML, mas não é IPC-2581. {1}", nome, T(MENU)))
    return _Leitor(raiz, caminho).montar()


def _n(e, chave, padrao=0.0):
    try:
        v = float(e.get(chave, padrao))
        return v if math.isfinite(v) else padrao
    except (TypeError, ValueError):
        return padrao


def _circulo(d, n=20):
    return [(d / 2 * math.cos(2 * math.pi * i / n), d / 2 * math.sin(2 * math.pi * i / n)) for i in range(n)]


def _ret_redondo(w, h, r, n=4):
    r = max(0.0, min(r, w / 2, h / 2))
    if r < 1e-4:
        return [(-w / 2, -h / 2), (w / 2, -h / 2), (w / 2, h / 2), (-w / 2, h / 2)]
    pts = []
    for cx, cy, a0 in ((w / 2 - r, h / 2 - r, 0), (r - w / 2, h / 2 - r, 90), (r - w / 2, r - h / 2, 180), (w / 2 - r, r - h / 2, 270)):
        for i in range(n + 1):
            a = math.radians(a0 + 90 * i / n)
            pts.append((cx + r * math.cos(a), cy + r * math.sin(a)))
    return pts


def _arco(x0, y0, x1, y1, cx, cy, horario):
    """Pontos do arco, sem repetir o primeiro."""
    r = math.hypot(x0 - cx, y0 - cy)
    a0, a1 = math.atan2(y0 - cy, x0 - cx), math.atan2(y1 - cy, x1 - cx)
    if horario and a1 >= a0 - 1e-9:
        a1 -= 2 * math.pi
    if not horario and a1 <= a0 + 1e-9:
        a1 += 2 * math.pi
    n = max(2, min(72, int(abs(a1 - a0) / math.radians(8)) + 1))
    pts = [(cx + r * math.cos(a0 + (a1 - a0) * i / n), cy + r * math.sin(a0 + (a1 - a0) * i / n)) for i in range(1, n)]
    return pts + [(x1, y1)]


class _Leitor:
    def __init__(self, raiz, caminho):
        self.raiz, self.caminho = raiz, caminho
        self.avisos = []
        self.esc = 1.0
        cab = next(raiz.iter("CadHeader"), None)
        if cab is not None:
            self.esc = self._unidade(cab)

    def _unidade(self, e):
        return UNIDADES.get(e.get("units", "MILLIMETER"), 1.0)

    # ---------- formas ----------
    def _forma(self, e, k):
        """Contorno (lista de pontos) de uma primitiva padrão ou None."""
        t = e.tag
        w, h = _n(e, "width") * k, _n(e, "height") * k
        if t == "Circle":
            return _circulo(_n(e, "diameter") * k)
        if t in ("RectRound", "RectCham"):
            r = _n(e, "radius", _n(e, "chamfer")) * k
            cantos = [e.get(c, "false") == "true" for c in ("upperRight", "upperLeft", "lowerRight", "lowerLeft")]
            return _ret_redondo(w, h, r if any(cantos) else 0)
        if t in ("RectCenter", "RectCorner"):
            if t == "RectCorner":
                a, b = _n(e, "lowerLeftX") * k, _n(e, "lowerLeftY") * k
                c, d = _n(e, "upperRightX") * k, _n(e, "upperRightY") * k
                return [(a, b), (c, b), (c, d), (a, d)]
            return _ret_redondo(w, h, 0)
        if t == "Oval":
            return _ret_redondo(w, h, min(w, h) / 2, 8)
        if t in ("Contour", "Outline"):
            p = e.find("Polygon")
            return self._poli(p, k) if p is not None else None
        if t == "UserSpecial":
            for f in e:
                r = self._forma(f, k)
                if r:
                    return r
        return None

    def _poli(self, p, k):
        pts = []
        for s in p:
            if s.tag == "PolyBegin" or s.tag == "PolyStepSegment":
                pts.append((_n(s, "x") * k, _n(s, "y") * k))
            elif s.tag == "PolyStepCurve" and pts:
                x, y = _n(s, "x") * k, _n(s, "y") * k
                pts += _arco(*pts[-1], x, y, _n(s, "centerX") * k, _n(s, "centerY") * k, s.get("clockwise") == "true")
        return pts

    def _colocar(self, pts, e):
        """Aplica Xform + Location do elemento aos pontos."""
        xf = e.find("Xform")
        rot, espelho = (0.0, False) if xf is None else (_n(xf, "rotation"), xf.get("mirror") == "true")
        loc = e.find("Location")
        x, y = (0.0, 0.0) if loc is None else (_n(loc, "x") * self.esc, _n(loc, "y") * self.esc)
        c, s = math.cos(math.radians(rot)), math.sin(math.radians(rot))
        m = -1 if espelho else 1
        return [(x + m * px * c - py * s, y + m * px * s + py * c) for px, py in pts], x, y

    # ---------- montagem ----------
    def montar(self) -> Placa:
        r = self.raiz
        self.formas = {}
        for dic in ("DictionaryStandard", "DictionaryUser"):
            for d in r.iter(dic):
                k = self._unidade(d)
                for ent in d:
                    for f in ent:
                        pts = self._forma(f, k)
                        if pts:
                            self.formas[ent.get("id")] = pts
                            break
        self.larguras = {}
        for d in r.iter("DictionaryLineDesc"):
            k = self._unidade(d)
            for ent in d:
                ld = ent.find("LineDesc")
                if ld is not None:
                    self.larguras[ent.get("id")] = _n(ld, "lineWidth") * k

        passo = next(r.iter("Step"), None)
        if passo is None:
            raise ErroDeLeitura(T("O IPC-2581 não contém a placa (falta a seção Step). {0}", T(MENU)))

        camadas, esp = self._empilhamento()
        funcoes = {c.get("name"): c.get("layerFunction", "") for c in r.iter("Layer")}
        lados = {c.get("name"): c.get("side", "") for c in r.iter("Layer")}
        cobres = {c.nome for c in camadas if c.tipo == "cobre"}
        cobres |= {n for n, f in funcoes.items() if f in ("CONDUCTOR", "SIGNAL", "PLANE", "MIXED")}
        if not any(c.tipo == "cobre" for c in camadas):
            camadas = [Camada(n, "cobre", 0.035) for n, f in funcoes.items() if n in cobres]
            self.avisos.append(T("O arquivo não informa o empilhamento: foi adotado cobre de 35 µm (1 oz)."))

        trilhas, pads, malhas, furos, seri = [], [], [], [], []
        for lf in passo.findall("LayerFeature"):
            nome = lf.get("layerRef")
            if nome in cobres:
                self._cobre(lf, nome, trilhas, pads, malhas)
            elif funcoes.get(nome) in ("DRILL", "ROUT"):
                self._furos(lf, furos)
            elif funcoes.get(nome) in ("SILKSCREEN", "LEGEND"):
                self._serigrafia(lf, "base" if lados.get(nome) == "BOTTOM" else "topo", seri)

        pecas = self._pecas(passo, pads, lados)
        contorno = self._contorno(passo, trilhas, pads)
        if not pads and not trilhas:
            raise ErroDeLeitura(T("O arquivo foi lido, mas não contém cobre. Pode conter só a lista de componentes ou o empilhamento. Exporte o IPC-2581 completo."))
        neg = {c.get("name") for c in r.iter("Layer") if c.get("polarity") == "NEGATIVE"} & cobres
        self._negativos(neg, contorno, trilhas, pads, malhas)
        nome = passo.get("name") or os.path.splitext(os.path.basename(self.caminho))[0]
        return Placa(nome, self.caminho, camadas, esp, contorno, trilhas, pads, malhas, furos, pecas, seri, self.avisos, negativas=neg)

    def _negativos(self, camadas, contorno, trilhas, pads, malhas):
        """Plano em negativo: o que está desenhado é o vazio. O cobre é a placa inteira menos isso."""
        from shapely.geometry import LineString, Polygon
        from shapely.ops import unary_union
        for cam in camadas:
            if len(contorno) < 3 or any(t.camada == cam and t.rede for t in trilhas):
                continue
            conta = Counter(p.rede for p in pads if p.camada == cam and eh_gnd(p.rede))
            rede = conta.most_common(1)[0][0] if conta and re.search(r"GND|GROUND|VSS|TERRA", cam, re.I) else ""
            vazios = [LineString([(t.x1, t.y1), (t.x2, t.y2)]).buffer(max(t.largura, .02) / 2, quad_segs=3) for t in trilhas if t.camada == cam]
            vazios += [Polygon(m.pontos, [c for c in m.recortes if len(c) > 2]).buffer(0) for m in malhas if m.camada == cam]
            vazios += [Polygon(p.contorno).buffer(0.1, quad_segs=3) for p in pads if p.camada == cam and len(p.contorno) > 2 and p.rede != rede]
            trilhas[:] = [t for t in trilhas if t.camada != cam]
            malhas[:] = [m for m in malhas if m.camada != cam]
            a = Polygon(contorno).buffer(0).buffer(-0.25)
            cobre = a.difference(unary_union(vazios)) if vazios else a
            ilhas = sorted((g for g in getattr(cobre, "geoms", [cobre]) if g.geom_type == "Polygon" and g.area > 0.2), key=lambda g: -g.area)
            for i, g in enumerate(ilhas):
                malhas.append(Malha(cam, rede if i == 0 else "", list(g.exterior.coords)[:-1], [list(q.coords)[:-1] for q in g.interiors]))
            self.avisos.append(T("A camada {0} é um plano desenhado em negativo: o cobre foi calculado", cam) + (T(" e a rede {0} foi atribuída pelo nome da camada.", rede) if rede else T(", mas o arquivo não informa a rede da camada.")))

    def _empilhamento(self):
        r, k = self.raiz, self.esc
        specs = {s.get("name"): s for s in r.iter("Spec")}
        func = {c.get("name"): c.get("layerFunction", "") for c in r.iter("Layer")}
        st = next(r.iter("Stackup"), None)
        if st is None:
            return [], 1.6
        saida = []
        for sl in sorted(st.iter("StackupLayer"), key=lambda e: _n(e, "sequence")):
            n = sl.get("layerOrGroupRef")
            f = func.get(n, "")
            tipo = "cobre" if f in ("CONDUCTOR", "SIGNAL", "PLANE", "MIXED") else "isolante" if f.startswith("DIEL") else None
            if not tipo:
                continue
            er, mat = None, ""
            ref = sl.find("SpecRef")
            sp = specs.get(ref.get("id")) if ref is not None else None
            if sp is not None:
                for d in sp.iter("Dielectric"):
                    if d.get("type") == "DIELECTRIC_CONSTANT" and d.find("Property") is not None:
                        er = _n(d.find("Property"), "value") or None
                g = sp.find("General/Property")
                mat = g.get("text", "") if g is not None else ""
            saida.append(Camada(n, tipo, _n(sl, "thickness") * k, er, mat))
        return saida, _n(st, "overallThickness") * k or 1.6

    def _largura(self, e):
        ld = e.find("LineDesc")
        if ld is not None:
            return _n(ld, "lineWidth") * self.esc
        ref = e.find("LineDescRef")
        return self.larguras.get(ref.get("id"), 0.0) if ref is not None else 0.0

    def _segmentos(self, base, e):
        """Segmentos (x1,y1,x2,y2,largura) de Line, Arc e Polyline."""
        k = self.esc
        dx, dy = base
        larg = self._largura(e)
        if e.tag == "Line":
            pts = [(_n(e, "startX") * k, _n(e, "startY") * k), (_n(e, "endX") * k, _n(e, "endY") * k)]
        elif e.tag == "Arc":
            a = (_n(e, "startX") * k, _n(e, "startY") * k)
            pts = [a] + _arco(*a, _n(e, "endX") * k, _n(e, "endY") * k, _n(e, "centerX") * k, _n(e, "centerY") * k, e.get("clockwise") == "true")
        elif e.tag == "Polyline":
            pts = self._poli(e, k)
        else:
            return
        for (a, b), (c, d) in zip(pts, pts[1:]):
            yield a + dx, b + dy, c + dx, d + dy, larg

    def _cobre(self, lf, camada, trilhas, pads, malhas):
        for s in lf.findall("Set"):
            rede = (s.get("net") or "").replace("{slash}", "/")
            for fe in s.findall("Features"):
                loc = fe.find("Location")
                base = (0.0, 0.0) if loc is None else (_n(loc, "x") * self.esc, _n(loc, "y") * self.esc)
                for e in fe.iter():
                    if e.tag in ("Line", "Arc", "Polyline"):
                        for seg in self._segmentos(base, e):
                            trilhas.append(Trilha(camada, rede, *seg))
                    elif e.tag == "Contour":
                        p = e.find("Polygon")
                        if p is None:
                            continue
                        pts = [(x + base[0], y + base[1]) for x, y in self._poli(p, self.esc)]
                        rec = [[(x + base[0], y + base[1]) for x, y in self._poli(c, self.esc)] for c in e.findall("Cutout")]
                        if len(pts) >= 3:
                            malhas.append(Malha(camada, rede, pts, rec))
            for p in s.findall("Pad"):
                ref = p.find("StandardPrimitiveRef")
                if ref is None:
                    ref = p.find("UserPrimitiveRef")
                forma = self.formas.get(ref.get("id")) if ref is not None else None
                if not forma:
                    continue
                pts, x, y = self._colocar(forma, p)
                pin = p.find("PinRef")
                pads.append(Pad(camada, rede, x, y, pts,
                                pin.get("componentRef", "") if pin is not None else "",
                                pin.get("pin", "") if pin is not None else ""))

    def _furos(self, lf, furos):
        k = self.esc
        for s in lf.findall("Set"):
            for h in s.iter("Hole"):
                furos.append(Furo(_n(h, "x") * k, _n(h, "y") * k, _n(h, "diameter") * k, h.get("platingStatus", "VIA"), (s.get("net") or "").replace("{slash}", "/")))
            for h in s.iter("SlotCavity"):
                loc = h.find("Location")
                if loc is not None:
                    ov = h.find("Oval")
                    d = min(_n(ov, "width"), _n(ov, "height")) * k if ov is not None else 0.6
                    furos.append(Furo(_n(loc, "x") * k, _n(loc, "y") * k, d, "RASGO", (s.get("net") or "").replace("{slash}", "/")))

    def _serigrafia(self, lf, lado, saida):
        for s in lf.findall("Set"):
            for fe in s.findall("Features"):
                loc = fe.find("Location")
                base = (0.0, 0.0) if loc is None else (_n(loc, "x") * self.esc, _n(loc, "y") * self.esc)
                for e in fe.iter():
                    if e.tag in ("Line", "Arc", "Polyline"):
                        segs = list(self._segmentos(base, e))
                        if segs:
                            pts = [segs[0][:2]] + [x[2:4] for x in segs]
                            saida.append((lado, max(segs[0][4], 0.1), pts))

    def _pecas(self, passo, pads, lados):
        valores, descr = {}, {}
        for it in self.raiz.iter("BomItem"):
            val = next((t.get("textualCharacteristicValue", "") for t in it.iter("Textual")
                        if t.get("textualCharacteristicName") == "Value"), "")
            for rd in it.findall("RefDes"):
                valores[rd.get("name")] = val
                descr[rd.get("name")] = it.get("description", "") or ""
        corpos = {}
        for pk in passo.findall("Package"):
            pts = []
            # o desenho de montagem é o corpo da peça; o Outline costuma ser a área de folga
            for caminho in ("AssemblyDrawing/Outline/Polygon", "Outline/Polygon"):
                p = pk.find(caminho)
                if p is not None:
                    pts = self._poli(p, self.esc)
                    if len(pts) >= 3:
                        break
            corpos[pk.get("name")] = pts
        por_ref = {}
        for p in pads:
            if p.peca:
                por_ref.setdefault(p.peca, {}).setdefault(p.pino, p.rede)
        saida = {}
        for c in passo.findall("Component"):
            ref = c.get("refDes", "")
            pk = c.get("packageRef", "")
            _, x, y = self._colocar([], c)
            corpo, _, _ = self._colocar(corpos.get(pk, []), c)
            xf = c.find("Xform")
            saida[ref] = Peca(ref, valores.get(ref) or self._valor(c.get("part", ""), pk), re.sub(r"_\d+$", "", pk), descr.get(ref, ""), x, y,
                              _n(xf, "rotation") if xf is not None else 0.0,
                              "base" if lados.get(c.get("layerRef")) == "BOTTOM" else "topo", corpo, por_ref.get(ref, {}))
        return saida

    @staticmethod
    def _valor(part, pk):
        base = re.sub(r"_\d+$", "", pk)
        return part.split(base + "_", 1)[1] if base and base + "_" in part else part

    def _contorno(self, passo, trilhas, pads):
        perfil = passo.find("Profile")
        if perfil is not None:
            p = perfil.find("Polygon")
            if p is not None:
                pts = self._poli(p, self.esc)
                if len(pts) >= 3:
                    return pts
        xs = [t.x1 for t in trilhas] + [t.x2 for t in trilhas] + [p.x for p in pads]
        ys = [t.y1 for t in trilhas] + [t.y2 for t in trilhas] + [p.y for p in pads]
        if not xs:
            return []
        self.avisos.append(T("O arquivo não informa o contorno da placa: foi adotado um retângulo em torno do cobre."))
        a, b, c, d = min(xs) - 2, min(ys) - 2, max(xs) + 2, max(ys) + 2
        return [(a, b), (c, b), (c, d), (a, d)]
