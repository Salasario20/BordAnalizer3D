"""Lê placas do Altium Designer (.PcbDoc), e dos parentes CircuitStudio, CircuitMaker e SOLIDWORKS PCB, sem precisar deles.

O arquivo é um "arquivo dentro do arquivo" (OLE): cada tipo de objeto tem a sua gaveta, com registros binários.
As medidas vêm em 1/10000 de mil. Só leitura.
"""
from __future__ import annotations

import hashlib
import math
import os
import re
import struct
import zlib

import olefile
from shapely.geometry import LineString, Point, Polygon
from shapely.ops import unary_union

from .idioma import T
from .ipc2581 import ErroDeLeitura, _circulo, _ret_redondo
from .modelo import Camada, Furo, Malha, Pad, Peca, Placa, Trilha

U = 2.54e-6                     # mm por unidade do Altium
NENHUM = 0xFFFF
TOPO, BASE, PLANO1, PLANO16, MULTI = 1, 32, 39, 54, 74
SERI = {33: "topo", 34: "base"}


def _props(b):
    """|CHAVE=valor|CHAVE=valor| -> dicionário. Quando existe a versão em UTF-8 da chave, ela vale."""
    d = {}
    for x in b.rstrip(b"\0\r\n").split(b"|"):
        k, s, v = x.partition(b"=")
        if s:
            k = k.decode("latin-1").strip().upper()
            if k.startswith("%UTF8%"):
                d[k[6:]] = v.decode("utf-8", "replace").strip("\r\n\0")
            else:
                d.setdefault(k, v.decode("cp1252", "replace").strip("\r\n\0"))
    return d


def _mm(t, padrao=0.0):
    m = re.match(r"\s*(-?[\d.]+(?:E[+-]?\d+)?)\s*(mil|mi|mm)?", t or "", re.I)
    if not m:
        return padrao
    return float(m.group(1)) * (1.0 if (m.group(2) or "").lower() == "mm" else 0.0254)


def _f(t, padrao=0.0):
    try:
        return float(t)
    except (TypeError, ValueError):
        return padrao


class _Fita:
    """Anda pelos bytes de um registro."""

    def __init__(self, b, i=0, fim=None):
        self.b, self.i, self.fim = b, i, len(b) if fim is None else fim

    def ler(self, fmt):
        n = struct.calcsize("<" + fmt)
        if self.i + n > self.fim:
            raise ErroDeLeitura(T("O arquivo do Altium está truncado."))
        v = struct.unpack_from("<" + fmt, self.b, self.i)
        self.i += n
        return v[0] if len(v) == 1 else v

    def pula(self, n):
        self.i += n

    @property
    def resta(self):
        return self.fim - self.i

    def bloco(self):
        """Próximo pedaço, precedido do tamanho."""
        n = self.ler("I") & 0xFFFFFF
        if self.i + n > self.fim:
            raise ErroDeLeitura(T("O arquivo do Altium está truncado."))
        f = _Fita(self.b, self.i, self.i + n)
        self.i += n
        return f

    def resto(self):
        return self.b[self.i:self.fim]


def _arco_pts(cx, cy, r, a0, a1):
    """Do ângulo a0 ao a1, em graus, no sentido anti-horário."""
    v = (a1 - a0) % 360 or 360.0
    n = max(2, min(96, int(v / 8) + 1))
    return [(cx + r * math.cos(math.radians(a0 + v * i / n)), cy + r * math.sin(math.radians(a0 + v * i / n))) for i in range(n + 1)]


def _vertices(vs):
    """Contorno com cantos em arco: (redondo, x, y, cx, cy, raio, a0, a1)."""
    pts = []
    for red, x, y, cx, cy, r, a0, a1 in vs:
        if red and r > 0:
            arco = _arco_pts(cx, cy, r, a0, a1)
            # o arco pode estar guardado ao contrário do sentido do contorno
            ref = pts[-1] if pts else (x, y)
            if math.dist(arco[-1], ref) < math.dist(arco[0], ref):
                arco.reverse()
            pts += arco
        else:
            pts.append((x, y))
    if len(pts) > 1 and math.dist(pts[0], pts[-1]) < 1e-6:
        pts.pop()
    return pts


def ler_altium(caminho, pasta=None) -> Placa:
    nome = os.path.basename(caminho)
    try:
        if not olefile.isOleFile(caminho):
            with open(caminho, "rb") as f:
                ini = f.read(200)
            if b"|RECORD=" in ini or b"PCB" in ini[:40]:
                raise ErroDeLeitura(T("{0} está no formato antigo de texto (ASCII). No Altium, use File > Save As e escolha PCB Binary Files.", nome))
            raise ErroDeLeitura(T("{0} não é uma placa do Altium.", nome))
        with olefile.OleFileIO(caminho) as o:
            return _Altium(o, caminho, pasta).montar()
    except ErroDeLeitura:
        raise
    except OSError as e:
        raise ErroDeLeitura(T("Não foi possível abrir {0} ({1}).", nome, getattr(e, 'strerror', None) or T("arquivo corrompido"))) from None
    except (ValueError, IndexError, KeyError, TypeError, AttributeError, struct.error) as e:
        import traceback
        traceback.print_exc()
        raise ErroDeLeitura(T("{0} está incompleto ou em uma versão do Altium não suportada. Exporte em IPC-2581 ou ODB++ e abra esse arquivo.", nome)) from e


class _Altium:
    def __init__(self, o, caminho, pasta):
        self.o, self.caminho, self.pasta, self.avisos = o, caminho, pasta, []
        self.gavetas = {"/".join(s).lower(): s for s in o.listdir()}

    def dados(self, nome):
        s = self.gavetas.get(f"{nome}/data".lower())
        return self.o.openstream(s).read() if s else b""

    def lista(self, nome, pula=0):
        f = _Fita(self.dados(nome))
        saida = []
        while f.resta >= 4 + pula:
            f.pula(pula)
            saida.append(_props(f.bloco().resto()))
        return saida

    def registros(self, nome, tipo, blocos=1):
        """Registros binários: um byte com o tipo e um ou mais blocos."""
        f = _Fita(self.dados(nome))
        while f.resta >= 5:
            t = f.ler("B")
            if t != tipo:
                raise ErroDeLeitura(T("A seção {0} do arquivo do Altium não pôde ser interpretada.", nome))
            b = [f.bloco() for _ in range(blocos)]
            yield b[0] if blocos == 1 else b

    # ---------- camadas ----------
    def empilhamento(self, p):
        """Segue a corrente de camadas: topo -> ... -> base."""
        seq, i = [], TOPO
        while i and i not in seq and len(seq) < 80:
            seq.append(i)
            i = int(_f(p.get(f"LAYER{i}NEXT"), 0))
        if BASE not in seq:
            seq = [TOPO, BASE]
        self.nomes, camadas, usados = {}, [], set()
        for k, i in enumerate(seq):
            n = p.get(f"LAYER{i}NAME") or f"Camada {i}"
            while n in usados:
                n += " (2)"
            usados.add(n)
            self.nomes[i] = n
            camadas.append(Camada(n, "cobre", _mm(p.get(f"LAYER{i}COPTHICK"), 0.0356) or 0.0356))
            if k < len(seq) - 1:
                camadas.append(Camada(f"isolante {k + 1}", "isolante", _mm(p.get(f"LAYER{i}DIELHEIGHT"), 0.2) or 0.2, _f(p.get(f"LAYER{i}DIELCONST"), 4.5) or 4.5, p.get(f"LAYER{i}DIELMATERIAL") or "FR-4"))
        self.ordem = seq
        self.placa_esp = sum(c.espessura for c in camadas)
        self.camadas = camadas

    def cobres(self, camada):
        """Nomes das camadas de cobre de um objeto."""
        if camada == MULTI:
            return [self.nomes[i] for i in self.ordem if not PLANO1 <= i <= PLANO16]
        return [self.nomes[camada]] if camada in self.nomes else []

    def rede(self, i):
        return self.redes[i] if i < len(self.redes) else ""

    # ---------- montagem ----------
    def montar(self):
        p = {}
        for b in self.lista("Board6"):
            for k, v in b.items():
                p.setdefault(k, v)
        if not p:
            raise ErroDeLeitura(T("Este arquivo do Altium não contém placa. Se for um esquema ou uma biblioteca, abra o .PcbDoc do projeto."))
        self.empilhamento(p)
        self.redes = [n.get("NAME", "") for n in self.lista("Nets6")]
        comps = self.lista("Components6")
        self.trilhas, self.pads, self.malhas, self.furos, self.seri, self.tinta = [], [], [], [], [], []
        refs, valores = self.textos(comps)
        self.chaves(comps, refs)
        contorno = self.contorno(p)
        self.ligados = {}
        self.ler_trilhas()
        self.ler_pads()
        self.ler_vias()
        self.recortes = []
        self.ler_malhas()
        self.planos(p, contorno)
        pecas = self.pecas(comps, valores)
        if not self.trilhas and not self.pads:
            raise ErroDeLeitura(T("Esta placa ainda não tem trilhas nem componentes."))
        nome = os.path.splitext(os.path.basename(self.caminho))[0]
        return Placa(nome, self.caminho, self.camadas, self.placa_esp, contorno, self.trilhas, self.pads, self.malhas, self.furos, pecas, self.seri, self.avisos, self.recortes, self.tinta)

    def contorno(self, p):
        vs, i = [], 0
        while f"VX{i}" in p and f"VY{i}" in p:
            g = lambda k: _mm(p.get(f"{k}{i}"))
            vs.append((_f(p.get(f"KIND{i}")) != 0, g("VX"), g("VY"), g("CX"), g("CY"), g("R"), _f(p.get(f"SA{i}")), _f(p.get(f"EA{i}"))))
            i += 1
        pts = _vertices(vs)
        a = Polygon(pts).buffer(0) if len(pts) >= 3 else None
        if a is not None and a.geom_type == "MultiPolygon":
            a = max(a.geoms, key=lambda q: q.area)
        if a is None or a.area < 1:
            raise ErroDeLeitura(T("O arquivo do Altium não traz o contorno da placa."))
        return list(a.exterior.coords)[:-1]

    def textos(self, comps):
        """Letreiros da serigrafia, e o nome e o valor que cada peça mostra."""
        largos, f = {}, _Fita(self.dados("WideStrings6"))
        while f.resta >= 8:
            i, n = f.ler("II")
            if n > f.resta:
                break
            largos[i] = f.b[f.i:f.i + n].decode("utf-16-le", "replace").rstrip("\0")
            f.pula(n)
        refs, vals = {}, {}
        from .kicad_pcb import _escrever
        for a, b in self.registros("Texts6", 5, 2):
            cam = a.ler("B")
            a.pula(6)
            c = a.ler("H")
            a.pula(4)
            x, y, h = a.ler("iii")
            a.ler("H")
            rot, esp, larg = a.ler("d"), a.ler("B"), a.ler("i")
            coment = desig = False
            t = None
            if a.resta >= 80:
                coment, desig = a.ler("B") != 0, a.ler("B") != 0
                a.pula(4 + 64 + 1 + 4)
                t = largos.get(a.ler("I"))
            if t is None:
                r = b.resto()
                t = r[1:1 + r[0]].decode("cp1252", "replace") if r else ""
            t = t.replace("\r\n", "\n").strip()
            if c < len(comps):
                if desig and t and not t.startswith("."):
                    refs[c] = t
                if coment and t and not t.startswith((".", "=", "*")):
                    vals[c] = t
                if desig and comps[c].get("NAMEON") == "FALSE" or coment and comps[c].get("COMMENTON") != "TRUE":
                    continue
            if cam in SERI and 0 < h * U < 30 and t and not re.fullmatch(r"[.'].*|.*[.']", t, re.S) and len(t) < 200:
                alt = h * U
                no = ["t", ["effects", ["font", ["size", str(alt), str(alt * .85)], ["thickness", str(max(larg * U, 0.08))]], ["justify", "left", "bottom", *(["mirror"] if esp else [])]]]
                tr, e = _escrever(t, x * U, y * U, rot, no)
                self.seri += [(SERI[cam], max(e, 0.08), q) for q in tr if len(q) > 1]
        return refs, vals

    def chaves(self, comps, refs):
        """Nome único de cada peça. O texto da placa vale mais que o do esquema (a pessoa pode ter renumerado)."""
        self.chave, usados = [], set()
        for i, c in enumerate(comps):
            r = refs.get(i) or c.get("SOURCEDESIGNATOR") or f"PECA{i + 1}"
            k = 2
            n = r
            while n in usados:
                n = f"{r}#{k}"
                k += 1
            usados.add(n)
            self.chave.append(n)
        self.com_desenho = {}

    def ler_trilhas(self):
        def poe(cam, rede, comp, pol, pts, w, borda):
            if cam in SERI:
                if len(pts) > 1:
                    self.seri.append((SERI[cam], max(w, 0.05), pts))
                if comp < len(self.chave):
                    self.com_desenho.setdefault(comp, []).extend(pts)
                return
            for c in self.cobres(cam) if not PLANO1 <= cam <= PLANO16 else ():
                self.trilhas += [Trilha(c, rede, *a, *b, w) for a, b in zip(pts, pts[1:]) if w > 0]
        self.riscos = {}                 # traços em camada de plano: ali eles são cortes, não cobre
        for f in self.registros("Tracks6", 4):
            cam, fl, guarda, rede, pol, comp = f.ler("BBBHHH")
            f.pula(4)
            x1, y1, x2, y2, w = f.ler("iiiii")
            pts = [(x1 * U, y1 * U), (x2 * U, y2 * U)]
            if guarda == 2 or fl & 2:
                continue
            if PLANO1 <= cam <= PLANO16:
                self.riscos.setdefault(cam, []).append(LineString(pts).buffer(max(w * U / 2, .01)))
            poe(cam, self.rede(rede), comp, pol, pts, w * U, fl & 2)
        for f in self.registros("Arcs6", 1):
            cam, fl, guarda, rede, pol, comp = f.ler("BBBHHH")
            f.pula(4)
            cx, cy, r = f.ler("iii")
            a0, a1, w = f.ler("ddi")
            if guarda == 2 or fl & 2 or r <= 0:
                continue
            pts = _arco_pts(cx * U, cy * U, r * U, a0, a1)
            if PLANO1 <= cam <= PLANO16:
                self.riscos.setdefault(cam, []).append(LineString(pts).buffer(max(w * U / 2, .01)))
            poe(cam, self.rede(rede), comp, pol, pts, w * U, fl & 2)
        for f in self.registros("Fills6", 6):
            cam, fl, guarda, rede = f.ler("BBBH")
            f.pula(2)
            comp = f.ler("H")
            f.pula(4)
            x1, y1, x2, y2, rot = f.ler("iiiid")
            if guarda == 2:
                continue
            cx, cy = (x1 + x2) / 2 * U, (y1 + y2) / 2 * U
            c, s = math.cos(math.radians(rot)), math.sin(math.radians(rot))
            a, b = (x2 - x1) / 2 * U, (y2 - y1) / 2 * U
            pts = [(cx + x * c - y * s, cy + x * s + y * c) for x, y in ((-a, -b), (a, -b), (a, b), (-a, b))]
            if cam in SERI:
                self.tinta.append((SERI[cam], pts))
            for n in self.cobres(cam) if not PLANO1 <= cam <= PLANO16 else ():
                self.malhas.append(Malha(n, self.rede(rede), pts))

    def ler_pads(self):
        soltos = 0
        self.anti = []                       # (rede, x, y, raio) do que atravessa a placa: abre buraco nos planos
        for blocos in self.registros("Pads6", 2, 6):
            r = blocos[0].resto()
            pino = r[1:1 + r[0]].decode("cp1252", "replace").strip() if r else ""
            f = blocos[4]
            cam, _, _, rede = f.ler("BBBH")
            f.pula(2)
            comp = f.ler("H")
            f.pula(4)
            x, y, tx, ty, mx, my, bx, by, furo = f.ler("iiiiiiiii")
            st, sm, sb = f.ler("BBB")
            rot, metal = f.ler("d"), f.ler("B") != 0
            f.pula(1)
            modo = f.ler("B")
            g, alt, canto, rasgo, rrot, dx, dy, meio = blocos[5], [0] * 32, [0] * 32, 0, 0.0, [0] * 32, [0] * 32, None
            forma_furo = 0
            if g.resta >= 596:
                ix, iy, ish = g.ler("29i"), g.ler("29i"), g.ler("29B")
                g.pula(1)
                forma_furo, rasgo, rrot = g.ler("B"), g.ler("i"), g.ler("d")
                dx, dy = g.ler("32i"), g.ler("32i")
                g.pula(1)
                alt, canto = g.ler("32B"), g.ler("32B")
                meio = ix, iy, ish
            px, py, n = x * U, y * U, self.rede(rede)
            if comp < len(self.chave):
                dono = self.chave[comp]
                self.ligados.setdefault(dono, {}).setdefault(pino, n)
            else:
                dono = ""
                soltos += 1
            if furo > 0:
                tipo = "NONPLATED" if not metal else "RASGO" if forma_furo == 2 and rasgo > furo * 1.02 else "PLATED"
                self.furos.append(Furo(px, py, furo * U, tipo, n))
                self.anti.append((n if metal else "", px, py, max(furo, rasgo) * U / 2, dono, pino))
            if not metal and max(tx, ty) <= furo * 1.01:
                continue                                    # furo de fixação, sem cobre
            for c in ([i for i in self.ordem if not PLANO1 <= i <= PLANO16] if cam == MULTI else [cam] if cam in self.nomes else []):
                k = 0 if c == TOPO else 31 if c == BASE else c - 1
                w, h, s = (tx, ty, st) if c == TOPO or modo == 0 else (bx, by, sb) if c == BASE else (mx, my, sm)
                if modo == 2 and meio and c not in (TOPO, BASE):
                    w, h, s = meio[0][c - 2], meio[1][c - 2], meio[2][c - 2]
                k = 0 if modo == 0 else k
                w, h = w * U, h * U
                if w <= 0 or h <= 0:
                    continue
                if s == 1 and alt[k] == 9:
                    pts = _ret_redondo(w, h, min(w, h) / 2 * canto[k] / 100)
                elif s == 1:
                    pts = _circulo(w, 20) if abs(w - h) < 1e-4 else _ret_redondo(w, h, min(w, h) / 2, 6)
                elif s == 3:
                    q = min(w, h) / 4
                    a, b = w / 2, h / 2
                    pts = [(a - q, -b), (a, q - b), (a, b - q), (a - q, b), (q - a, b), (-a, b - q), (-a, q - b), (q - a, -b)]
                else:
                    pts = _ret_redondo(w, h, 0)
                co, se = math.cos(math.radians(rot)), math.sin(math.radians(rot))
                ox, oy = dx[k] * U, dy[k] * U
                self.pads.append(Pad(self.nomes[c], n, px, py, [(px + (a + ox) * co - (b + oy) * se, py + (a + ox) * se + (b + oy) * co) for a, b in pts], dono, pino))

    def ler_vias(self):
        for f in self.registros("Vias6", 3):
            f.pula(3)
            n = self.rede(f.ler("H"))
            f.pula(8)
            x, y, d, furo, a, b = f.ler("iiiiBB")
            px, py = x * U, y * U
            a, b = a if a in self.ordem else TOPO, b if b in self.ordem else BASE
            i, j = sorted((self.ordem.index(a), self.ordem.index(b)))
            forma = [(px + u, py + v) for u, v in _circulo(d * U, 16)]
            self.pads += [Pad(self.nomes[c], n, px, py, forma) for c in self.ordem[i:j + 1] if not PLANO1 <= c <= PLANO16]
            self.furos.append(Furo(px, py, furo * U, "VIA", n))
            self.anti.append((n, px, py, furo * U / 2, "", ""))

    def regiao(self, f, estendida):
        """(camada, tipo, guarda, rede, polígono, peça, contorno, furos)"""
        cam, _, guarda, rede, pol, comp = f.ler("BBBHHH")
        f.pula(5)
        nf = f.ler("H")
        f.pula(2)
        p = _props(f.bloco().resto())
        n = f.ler("I") + (1 if estendida else 0)
        if n * 16 > f.resta + 64:
            raise ErroDeLeitura(T("O arquivo do Altium está truncado."))
        if estendida:
            vs = []
            for _ in range(n):
                red, x, y, cx, cy, r, a0, a1 = f.ler("Biiiiidd")
                vs.append((red != 0, x * U, y * U, cx * U, cy * U, r * U, a0, a1))
            pts = _vertices(vs)
        else:
            v = f.ler(f"{2 * n}d")
            pts = [(v[2 * i] * U, v[2 * i + 1] * U) for i in range(n)]
        furos = []
        for _ in range(nf):
            m = f.ler("I")
            v = f.ler(f"{2 * m}d") if m else ()
            furos.append([(v[2 * i] * U, v[2 * i + 1] * U) for i in range(m)])
        tipo = "recorte" if p.get("ISBOARDCUTOUT") == "TRUE" else int(_f(p.get("KIND"), 0))
        return cam, tipo, guarda, self.rede(rede), pol, comp, pts, [q for q in furos if len(q) >= 3]

    def ler_malhas(self):
        """O preenchimento das malhas está em Regions6; as áreas desenhadas à mão, em ShapeBasedRegions6."""
        self.no_plano = {}
        donos = [self.rede(int(_f(q.get("NET"), NENHUM))) for q in self.lista("Polygons6")]
        cheias = set()
        tem_forma = bool(self.dados("ShapeBasedRegions6"))
        for nome, est in (("Regions6", False), ("ShapeBasedRegions6", True)):
            for f in self.registros(nome, 11):
                cam, tipo, guarda, rede, pol, comp, pts, furos = self.regiao(f, est)
                if len(pts) < 3 or guarda == 2:
                    continue
                if tipo == "recorte":
                    if est or not tem_forma:
                        self.recortes.append(pts)
                    continue
                if tipo != 0:
                    continue
                if pol != NENHUM:
                    if est:
                        continue
                    rede = rede or (donos[pol] if pol < len(donos) else "")
                    cheias.add(pol)
                elif not est and tem_forma:
                    continue
                if cam in SERI:
                    self.tinta.append((SERI[cam], pts))
                elif PLANO1 <= cam <= PLANO16:
                    self.no_plano.setdefault(cam, []).append((rede, pts))
                elif cam in self.nomes or cam == MULTI:
                    for c in self.cobres(cam):
                        self.malhas.append(Malha(c, rede, pts, furos))
        if donos and not cheias:
            self.avisos.append(T("Os planos de cobre não estão preenchidos. No Altium, use Tools > Polygon Pours > Repour All e salve, para que o cobre apareça completo."))

    def planos(self, p, contorno):
        """Plano interno do Altium é desenhado ao contrário: tudo é cobre, menos o que foi riscado e a folga dos furos."""
        base = Polygon(contorno).buffer(0).buffer(-0.5)
        for c in [c for c in self.ordem if PLANO1 <= c <= PLANO16]:
            nome, dono = self.nomes[c], p.get(f"PLANE{c - PLANO1 + 1}NETNAME", "")
            partes = [(r or dono, Polygon(q).buffer(0)) for r, q in self.no_plano.get(c, [])] or [(dono, base)]
            cortes = unary_union(self.riscos.get(c, []))
            for rede, area in partes:
                if rede.startswith("(") or area.is_empty:
                    rede = ""
                folgas = unary_union([Point(x, y).buffer(r + 0.25, quad_segs=3) for n, x, y, r, _, _ in self.anti if n != rede or not n])
                a = area.intersection(base).difference(folgas)
                a = a.difference(cortes) if not cortes.is_empty else a
                # quem é da mesma rede encosta no plano: é por ali que a corrente troca de camada
                self.pads += [Pad(nome, n, x, y, [(x + u, y + v) for u, v in _circulo(2 * r + 0.2, 12)], d, k) for n, x, y, r, d, k in self.anti if n and n == rede and area.contains(Point(x, y))]
                for q in getattr(a, "geoms", [a]):
                    if q.geom_type == "Polygon" and q.area > 0.05:
                        self.malhas.append(Malha(nome, rede, list(q.exterior.coords)[:-1], [list(r.coords)[:-1] for r in q.interiors]))
            self.avisos.append(T("A camada {0} é um plano interno: o cobre foi calculado com folga de 0,25 mm em torno dos furos.", nome))

    # ---------- peças ----------
    def parametros(self):
        """{código da peça: {parâmetro: valor}}: fabricante, código do fabricante, valor..."""
        f, saida, atual = _Fita(self.dados("PrimitiveParameters")), {}, None
        while f.resta >= 4:
            q = _props(f.bloco().resto())
            if "PRIMITIVEID" in q:
                atual = saida.setdefault(q["PRIMITIVEID"], {})
            elif atual is not None and q.get("NAME"):
                atual.setdefault(q["NAME"].strip().lower(), q.get("VALUE", "").strip())
        return saida

    def modelos(self):
        """{número da peça: [modelos 3D]}: os STEP guardados dentro do próprio arquivo, na convenção do KiCad."""
        if not self.pasta:
            return {}
        cat = {}
        for i, m in enumerate(self.lista("Models")):
            s = self.gavetas.get(f"models/{i}")
            if s and m.get("ID"):
                cat[m["ID"]] = s
        saida, pronto = {}, {}
        try:
            for f in self.registros("ComponentBodies6", 12):
                f.pula(7)
                comp = f.ler("H")
                f.pula(9)
                q = _props(f.bloco().resto())
                ident = q.get("MODELID")
                if comp >= len(self.chave) or q.get("MODEL.EMBED") != "TRUE" or ident not in cat or int(_f(q.get("MODEL.MODELTYPE"), 1)) != 1:
                    continue
                if ident not in pronto:
                    pronto[ident] = self.extrair(cat[ident])
                if pronto[ident]:
                    saida.setdefault(comp, []).append((pronto[ident], q))
        except ErroDeLeitura:
            pass                                        # sem os modelos 3D, a placa abre do mesmo jeito
        return saida

    def extrair(self, s):
        try:
            b = zlib.decompress(self.o.openstream(s).read())
        except (zlib.error, OSError):
            return None
        if b"ISO-10303" not in b[:400]:
            return None
        arq = os.path.join(self.pasta, "altium-" + hashlib.sha256(b).hexdigest()[:24] + ".step")
        if not os.path.exists(arq):
            with open(arq + ".tmp", "wb") as f:
                f.write(b)
            os.replace(arq + ".tmp", arq)
        os.utime(arq, (946684800, 946684800))           # data fixa: a peça convertida é reaproveitada da próxima vez
        return arq

    def colocar(self, q, x0, y0, rot, base):
        """Posição do modelo em relação à peça, como o KiCad guarda."""
        ox, oy, oz = _mm(q.get("MODEL.2D.X")) - x0, _mm(q.get("MODEL.2D.Y")) - y0, _mm(q.get("MODEL.3D.DZ"))
        rx, ry, rz = (_f(q.get(f"MODEL.3D.ROT{e}")) for e in "XYZ")
        corpo, giro = _f(q.get("MODEL.2D.ROTATION")), rot
        corpo = corpo if base else -corpo
        if base:
            oy, giro = -oy, -rot
        if (int(_f(q.get("BODYPROJECTION"))) == 1) != base:
            rx, rz, oz = rx + 180, -rz, -self.placa_esp - oz
        a = math.radians(-giro)
        c, s = math.cos(a), math.sin(a)
        return [ox * c - oy * s, ox * s + oy * c, oz], [1.0, 1.0, 1.0], [-rx, -ry, -rz + corpo + giro]

    def pecas(self, comps, valores):
        par, mod, saida = self.parametros(), self.modelos(), {}
        por = {}
        for d in self.pads:
            if d.peca:
                por.setdefault(d.peca, []).extend(d.contorno)
        for i, c in enumerate(comps):
            ref = self.chave[i]
            q = par.get(c.get("UNIQUEID", ""), {})
            x, y, rot = _mm(c.get("X")), _mm(c.get("Y")), _f(c.get("ROTATION"))
            base = c.get("LAYER", "").upper().startswith("BOTTOM")
            codigo = next((q[k] for k in ("manufacturer part number", "manufacturer pn", "manufacturer part", "mpn", "manufacturer part number 1", "partnumber", "part number") if q.get(k)), "")
            passivo = re.match(r"(R|C|L|FB|D|LED)\d", ref)
            valor = (q.get("value") or valores.get(i) or codigo) if passivo else (codigo or valores.get(i) or q.get("value"))
            valor = valor or valores.get(i) or q.get("comment") or c.get("SOURCELIBREFERENCE") or ""
            desc = " · ".join(dict.fromkeys(t for t in (c.get("SOURCEDESCRIPTION", ""), q.get("description", ""), q.get("manufacturer", ""), codigo if codigo != valor else "", valores.get(i, "") if valores.get(i) != valor else "") if t))
            pts = self.com_desenho.get(i) or por.get(ref) or []
            corpo = []
            if pts:
                a, b, d, e = min(u for u, _ in pts), min(v for _, v in pts), max(u for u, _ in pts), max(v for _, v in pts)
                corpo = [(a, b), (d, b), (d, e), (a, e)]
            if ref not in self.ligados and not mod.get(i):
                continue                                # logotipo, marca: não é peça
            saida[ref] = Peca(ref, valor, c.get("PATTERN", ""), desc, x, y, rot, "base" if base else "topo", corpo, self.ligados.get(ref, {}),
                              str(q.get("dnp", q.get("fitted", ""))).lower() not in ("dnp", "true", "yes", "not fitted", "1"), [(a, *self.colocar(w, x, y, rot, base)) for a, w in mod.get(i, [])],
                              origem=c.get("SOURCEUNIQUEID", "") + "|" + c.get("SOURCEHIERARCHICALPATH", ""))
        return saida


__all__ = ["ler_altium"]
