"""Lê placas do Eagle 6 em diante e do Fusion Electronics (.brd em XML)."""
from __future__ import annotations

import html
import math
import os
import re
import xml.etree.ElementTree as ET

from .idioma import T
from .ipc2581 import ErroDeLeitura, _circulo, _ret_redondo
from .kicad_pcb import _escrever, _Kicad
from .malhas import preencher
from .modelo import Camada, Furo, Pad, Peca, Placa, Trilha

TROCA = {1: 16, 16: 1, 21: 22, 22: 21, 25: 26, 26: 25, 51: 52, 52: 51}
SERI = {21: "topo", 25: "topo", 22: "base", 26: "base"}


def _mm(t, padrao=0.0):
    m = re.match(r"\s*(-?[\d.]+)\s*(mil|mm|inch|mic|in)?", t or "")
    return float(m.group(1)) * {"mil": .0254, "inch": 25.4, "in": 25.4, "mic": .001}.get(m.group(2), 1.0) if m else padrao


def _g(e, k, padrao=0.0):
    try:
        return float(e.get(k, padrao))
    except (TypeError, ValueError):
        return padrao


def _rot(e):
    m = re.match(r"(S?)(M?)(?:S?)R(-?[\d.]+)", e.get("rot", "R0") or "R0")
    return (float(m.group(3)), bool(m.group(2))) if m else (0.0, False)


def _curva(a, b, graus):
    """Arco do Eagle: pontos das pontas e o ângulo do meio."""
    if abs(graus) < 0.1 or a == b:
        return [a, b]
    dx, dy = b[0] - a[0], b[1] - a[1]
    t = math.radians(graus)
    h = 1 / math.tan(t / 2) / 2
    cx, cy = (a[0] + b[0]) / 2 - dy * h, (a[1] + b[1]) / 2 + dx * h
    r, a0 = math.hypot(a[0] - cx, a[1] - cy), math.atan2(a[1] - cy, a[0] - cx)
    n = max(2, int(abs(graus) / 8) + 1)
    return [a] + [(cx + r * math.cos(a0 + t * i / n), cy + r * math.sin(a0 + t * i / n)) for i in range(1, n)] + [b]


def ler_eagle(caminho) -> Placa:
    nome = os.path.basename(caminho)
    try:
        with open(caminho, "rb") as f:
            b = f.read()
    except OSError as e:
        raise ErroDeLeitura(T("Não foi possível abrir {0} ({1}).", nome, e.strerror)) from None
    if b"<eagle" not in b[:4000]:
        raise ErroDeLeitura(T("{0} não é uma placa do Eagle 6 ou posterior. Se for de uma versão anterior, abra no Eagle ou no Fusion e salve novamente.", nome))
    if b"<!ENTITY" in b[:20000]:
        raise ErroDeLeitura(T("{0} tem um cabeçalho recusado por segurança. Salve novamente no Eagle.", nome))
    try:
        r = ET.fromstring(b)
        placa = r.find("drawing/board")
        if placa is None:
            raise ErroDeLeitura(T("{0} é um arquivo do Eagle, mas não é placa. Abra o .brd do projeto.", nome))
        return _Eagle(r, placa, caminho).montar()
    except ErroDeLeitura:
        raise
    except (ET.ParseError, ValueError, TypeError, AttributeError, IndexError, KeyError) as e:
        import traceback
        traceback.print_exc()
        raise ErroDeLeitura(T("{0} está incompleto ou em um formato não suportado.", nome)) from e


class _Eagle:
    def __init__(self, raiz, placa, caminho):
        self.raiz, self.p, self.caminho, self.avisos = raiz, placa, caminho, []
        self.regra = {q.get("name"): q.get("value", "") for q in placa.findall("designrules/param")}

    def r(self, k, padrao):
        return _mm(self.regra.get(k), padrao)

    def anel(self, furo, tipo, onde):
        """Diâmetro automático: furo mais o anel das regras de projeto."""
        a = furo * _mm(self.regra.get(f"rv{tipo}{onde}"), .25)
        return furo + 2 * min(max(a, self.r(f"rlMin{tipo}{onde}", .254)), self.r(f"rlMax{tipo}{onde}", .508))

    def montar(self):
        self.ordem = [int(n) for n in re.findall(r"\d+", re.sub(r"\[\d+:|:\d+\]|:\d+", "", self.regra.get("layerSetup", "(1*16)")))]
        self.ordem = sorted({n for n in self.ordem if 1 <= n <= 16} | {1, 16})
        rot = {int(l.get("number")): l.get("name") for l in self.raiz.findall("drawing/layers/layer")}
        self.nomes = {n: rot.get(n, f"Camada {n}") for n in self.ordem}
        cu, iso = self.regra.get("mtCopper", "").split(), self.regra.get("mtIsolate", "").split()
        camadas = []
        for k, n in enumerate(self.ordem):
            camadas.append(Camada(self.nomes[n], "cobre", _mm(cu[n - 1], .035) if n <= len(cu) else .035))
            if k < len(self.ordem) - 1:
                camadas.append(Camada(f"isolante {k + 1}", "isolante", _mm(iso[n - 1], .2) if n <= len(iso) else 1.5 / (len(self.ordem) - 1), 4.5, "FR4"))
        esp = sum(c.espessura for c in camadas)
        if len(self.ordem) > 2 and not .3 < esp < 6:
            self.avisos.append(T("O empilhamento do Eagle não parece configurado. Confira a espessura das camadas."))
        self.trilhas, self.pads, self.furos, self.seri, self.tinta, self.borda, self.malhas, self.encher = [], [], [], [], [], [], [], []
        rede_de = {}
        for s in self.p.findall("signals/signal"):
            for c in s.findall("contactref"):
                rede_de[c.get("element"), c.get("pad")] = s.get("name")
        ident = lambda a, b, c=None: (a, b, c or "")
        pacotes = {ident(l.get("name"), k.get("name"), l.get("urn")): k for l in self.p.findall("libraries/library") for k in l.findall("packages/package")}
        pecas = {}
        for e in self.p.findall("elements/element"):
            k = pacotes.get(ident(e.get("library"), e.get("package"), e.get("library_urn")))
            if k is None:
                k = next((v for q, v in pacotes.items() if q[:2] == (e.get("library"), e.get("package"))), None)
            if k is not None:
                self.peca(e, k, rede_de, pecas)
        for g in self.p.findall("plain/*"):
            self.desenho(g, lambda x, y: (x, y), False, 0, {})
            if g.tag == "hole":
                self.furos.append(Furo(_g(g, "x"), _g(g, "y"), _g(g, "drill"), "NONPLATED"))
        self.sinais()
        contorno, recortes = _Kicad._contorno(self, self.borda, self.trilhas, self.pads)
        self.avisos = [a.replace("(Edge.Cuts)", "(camada 20, Dimension)") for a in self.avisos]
        if not self.trilhas and not self.pads:
            raise ErroDeLeitura(T("Esta placa ainda não tem trilhas nem componentes."))
        if self.encher:
            self.malhas += preencher(contorno, recortes, self.trilhas, self.pads, self.furos, self.malhas, self.encher, self.r("mdCopperDimension", .25))
            self.avisos.append(T("O Eagle não grava o preenchimento dos planos de cobre: o preenchimento foi calculado com as folgas da placa."))
        nome = os.path.splitext(os.path.basename(self.caminho))[0]
        return Placa(nome, self.caminho, camadas, esp, contorno, self.trilhas, self.pads, self.malhas, self.furos, pecas, self.seri, self.avisos, recortes, self.tinta)

    def desenho(self, g, pos, espelha, giro, troca):
        """Serigrafia e contorno da placa, tanto soltos quanto dentro de uma peça."""
        cam = int(g.get("layer", 0))
        cam = TROCA.get(cam, cam) if espelha else cam
        if cam not in SERI and cam != 20:
            return
        pts, cheio, w = [], False, _g(g, "width")
        if g.tag == "wire":
            pts = _curva((_g(g, "x1"), _g(g, "y1")), (_g(g, "x2"), _g(g, "y2")), _g(g, "curve"))
        elif g.tag == "circle":
            pts = [(_g(g, "x") + a, _g(g, "y") + b) for a, b in _circulo(2 * _g(g, "radius"), 40)]
            pts.append(pts[0])
        elif g.tag == "rectangle":
            a, b, c, d = _g(g, "x1"), _g(g, "y1"), _g(g, "x2"), _g(g, "y2")
            t, (mx, my) = math.radians(_rot(g)[0]), ((a + c) / 2, (b + d) / 2)
            pts = [(mx + (x - mx) * math.cos(t) - (y - my) * math.sin(t), my + (x - mx) * math.sin(t) + (y - my) * math.cos(t)) for x, y in ((a, b), (c, b), (c, d), (a, d))]
            cheio = True
        elif g.tag == "polygon":
            pts, cheio = self.poligono(g), True
        elif g.tag == "text" and cam != 20:
            t = (g.text or "").strip()
            for a, b in troca.items():
                t = t.replace(a, b)
            if t and not t.startswith(">") and len(t) < 200:
                h = _g(g, "size", 1.27)
                r, m = _rot(g)
                x, y = pos(_g(g, "x"), _g(g, "y"))
                al = g.get("align", "bottom-left")
                no = ["t", ["effects", ["font", ["size", str(h), str(h * .85)], ["thickness", str(max(h * _g(g, "ratio", 8) / 100, .08))]], ["justify", *(k for k in ("left", "right", "top", "bottom") if k in al), *(["mirror"] if SERI[cam] == "base" else [])]]]
                ang = (180 - r if espelha else r) + giro if m != espelha and espelha else r + giro
                tr, e = _escrever(t, x, y, ang, no)
                self.seri += [(SERI[cam], e, q) for q in tr if len(q) > 1]
            return
        if len(pts) < 2:
            return
        pts = [pos(*q) for q in pts]
        if cam == 20:
            self.borda.append(pts + ([pts[0]] if cheio else []))
        elif cheio:
            self.tinta.append((SERI[cam], pts))
        else:
            self.seri.append((SERI[cam], max(w, .05), pts))

    @staticmethod
    def poligono(g):
        v = g.findall("vertex")
        pts = []
        for a, b in zip(v, v[1:] + v[:1]):
            pts += _curva((_g(a, "x"), _g(a, "y")), (_g(b, "x"), _g(b, "y")), _g(a, "curve"))[:-1]
        return pts

    def peca(self, e, k, rede_de, pecas):
        ref, x0, y0 = e.get("name"), _g(e, "x"), _g(e, "y")
        rot, esp = _rot(e)
        c, s, m = math.cos(math.radians(rot)), math.sin(math.radians(rot)), -1 if esp else 1
        pos = lambda x, y: (x0 + m * x * c - y * s, y0 + m * x * s + y * c)
        # peça espelhada gira ao contrário dentro dela
        gira = lambda r: rot + (-r if esp else r)
        at = {a.get("name", "").upper(): a.get("value", "") for a in e.findall("attribute") if a.get("value")}
        troca = {">NAME": ref, ">Name": ref, ">VALUE": e.get("value", ""), ">Value": e.get("value", "")}
        solto = e.get("smashed") == "yes"
        ligados, corpo = {}, []
        for g in k:
            if g.tag in ("wire", "circle", "rectangle", "polygon", "text"):
                if g.tag == "text" and solto and (g.text or "").strip().startswith(">"):
                    continue
                self.desenho(g, pos, esp, rot, troca)
                cam = int(g.get("layer", 0))
                if cam in (21, 51) and g.tag == "wire":
                    corpo += [(_g(g, "x1"), _g(g, "y1")), (_g(g, "x2"), _g(g, "y2"))]
                cam = TROCA.get(cam, cam) if esp else cam
                if cam in self.nomes and g.tag == "wire":
                    q = [pos(*z) for z in _curva((_g(g, "x1"), _g(g, "y1")), (_g(g, "x2"), _g(g, "y2")), _g(g, "curve"))]
                    self.trilhas += [Trilha(self.nomes[cam], "", *a, *b, _g(g, "width")) for a, b in zip(q, q[1:]) if _g(g, "width") > 0]
            elif g.tag == "hole":
                self.furos.append(Furo(*pos(_g(g, "x"), _g(g, "y")), _g(g, "drill"), "NONPLATED"))
            elif g.tag in ("pad", "smd"):
                pino = g.get("name")
                n = rede_de.get((ref, pino), "")
                px, py = pos(_g(g, "x"), _g(g, "y"))
                ligados.setdefault(pino, n)
                ang = math.radians(gira(_rot(g)[0]))
                co, se = math.cos(ang), math.sin(ang)
                if g.tag == "smd":
                    w, h = _g(g, "dx"), _g(g, "dy")
                    red = max(_g(g, "roundness") / 100, min(max(_mm(self.regra.get("srRoundness")) * min(w, h) / 2, self.r("srMinRoundness", 0)), self.r("srMaxRoundness", 0)) / (min(w, h) / 2 or 1))
                    cam = int(g.get("layer", 1))
                    formas = [((TROCA.get(cam, cam) if esp else cam), _ret_redondo(w, h, min(w, h) / 2 * min(red, 1)))]
                else:
                    furo = _g(g, "drill")
                    self.furos.append(Furo(px, py, furo, "PLATED", n))
                    formas = []
                    for cam in self.ordem:
                        d = _g(g, "diameter")
                        d = max(d, self.anel(furo, "Pad", "Top" if cam == 1 else "Bottom" if cam == 16 else "Inner")) if d else self.anel(furo, "Pad", "Top" if cam == 1 else "Bottom" if cam == 16 else "Inner")
                        f = g.get("shape", "round") if cam in (1, 16) else "round"
                        al = 1 + self.regra_num("psElongationLong", 100) / 100
                        if f == "square":
                            q = _ret_redondo(d, d, 0)
                        elif f == "octagon":
                            z = d / 2 * math.tan(math.pi / 8)
                            q = [(z, -d / 2), (d / 2, -z), (d / 2, z), (z, d / 2), (-z, d / 2), (-d / 2, z), (-d / 2, -z), (-z, -d / 2)]
                        elif f in ("long", "offset"):
                            q = _ret_redondo(d * al, d, d / 2, 6)
                            if f == "offset":
                                q = [(a + d * (al - 1) / 2, b) for a, b in q]
                        else:
                            q = _circulo(d, 20)
                        formas.append((cam, q))
                for cam, q in formas:
                    if cam in self.nomes:
                        self.pads.append(Pad(self.nomes[cam], n, px, py, [(px + (m * a if g.tag == "pad" else a) * co - b * se, py + (m * a if g.tag == "pad" else a) * se + b * co) for a, b in q], ref, pino))
        for a in e.findall("attribute"):
            if solto and a.get("display", "value") not in ("off",) and a.get("layer") and a.get("name") in ("NAME", "VALUE"):
                falso = ET.Element("text", {q: v for q, v in a.attrib.items() if q in ("x", "y", "size", "layer", "ratio", "rot", "align")})
                falso.text = ref if a.get("name") == "NAME" else e.get("value", "")
                self.desenho(falso, lambda x, y: (x, y), False, 0, {})
        if not ligados:
            return
        mpn = next((at[q] for q in ("MPN", "MANUFACTURER_PART_NUMBER", "MF_PN", "PARTNO", "PART_NUMBER") if at.get(q)), "")
        v = e.get("value", "")
        passivo = re.match(r"(R|C|L|FB|D|LED)\d", ref)
        desc = " ".join(re.sub(r"<[^>]+>", " ", html.unescape(k.findtext("description") or "")).split())[:120]
        if corpo:
            a, b, d, f = min(q for q, _ in corpo), min(q for _, q in corpo), max(q for q, _ in corpo), max(q for _, q in corpo)
            corpo = [pos(*q) for q in ((a, b), (d, b), (d, f), (a, f))]
        valor = v or mpn if passivo else mpn or v
        pecas[ref] = Peca(ref, valor or k.get("name"), k.get("name"), " · ".join(q for q in (v if valor != v else mpn if valor != mpn else "", at.get("DESCRIPTION", ""), desc) if q), x0, y0, rot, "base" if esp else "topo", corpo, ligados, e.get("populate", "yes") != "no")

    def regra_num(self, k, padrao):
        try:
            return float(self.regra.get(k, padrao))
        except ValueError:
            return padrao

    def sinais(self):
        folga = max(self.r("mdWireWire", .2), self.r("mdWirePad", .2))
        for s in self.p.findall("signals/signal"):
            n = s.get("name")
            for w in s.findall("wire"):
                cam = int(w.get("layer", 0))
                if cam in self.nomes and _g(w, "width") > 0:
                    q = _curva((_g(w, "x1"), _g(w, "y1")), (_g(w, "x2"), _g(w, "y2")), _g(w, "curve"))
                    self.trilhas += [Trilha(self.nomes[cam], n, *a, *b, _g(w, "width")) for a, b in zip(q, q[1:])]
            for v in s.findall("via"):
                x, y, furo = _g(v, "x"), _g(v, "y"), _g(v, "drill")
                a, b = (int(q) for q in (v.get("extent", "1-16").split("-") + ["16"])[:2])
                for cam in self.ordem:
                    if min(a, b) <= cam <= max(a, b):
                        d = max(_g(v, "diameter"), self.anel(furo, "Via", "Outer" if cam in (1, 16) else "Inner"))
                        self.pads.append(Pad(self.nomes[cam], n, x, y, [(x + p, y + q) for p, q in _circulo(d, 16)]))
                self.furos.append(Furo(x, y, furo, "VIA", n))
            for g in s.findall("polygon"):
                cam, pts = int(g.get("layer", 0)), self.poligono(g)
                if cam in self.nomes and len(pts) >= 3 and g.get("pour", "solid") != "cutout":
                    self.encher.append((self.nomes[cam], n, pts, max(_g(g, "isolate"), folga), int(_g(g, "rank", 1)), _g(g, "width", .2)))
            # área de recorte: vira obstáculo sem rede
        for s in self.p.findall("signals/signal"):
            for g in s.findall("polygon"):
                if g.get("pour") == "cutout" and int(g.get("layer", 0)) in self.nomes:
                    self.encher = [(c, n, self._menos(q, self.poligono(g)) if c == self.nomes[int(g.get("layer"))] else q, f, o, w) for c, n, q, f, o, w in self.encher]

    @staticmethod
    def _menos(pts, corte):
        from shapely.geometry import Polygon
        a = Polygon(pts).buffer(0).difference(Polygon(corte).buffer(0))
        a = max(getattr(a, "geoms", [a]), key=lambda q: q.area)
        return list(a.exterior.coords)[:-1] if not a.is_empty and not a.interiors else pts
