"""Lê o .kicad_pcb direto, sem precisar do KiCad. Só leitura. Serve para arquivos do KiCad 6 em diante.

No KiCad o Y cresce para baixo; aqui ele é invertido na entrada, para ficar igual ao IPC-2581.
"""
from __future__ import annotations

import json
import math
import os
import re
import unicodedata

from .idioma import T
from .ipc2581 import ErroDeLeitura, _arco, _circulo, _ret_redondo
from .geometria import _area, poligonos
from .nucleo import arvore
from .modelo import Camada, Furo, Malha, Pad, Peca, Placa, Trilha

FICA = ("Edge.Cuts", "F.SilkS", "B.SilkS", "F.Fab", "B.Fab")
_DESENHO = re.compile(r"\n(\t| {2,4})(\1?)\((?:fp|gr)_(?:line|poly|arc|circle|rect|curve)\b(?:[^\n]*\)(?=\n)|[^\n]*\n(?:\1\2(?:\t| {2}).*\n)+?\1\2\))")
_CAMADA = re.compile(r'\(layer "?([^")\s]+)"?\)')


def _um(no, nome):
    for x in no:
        if x.__class__ is list and x and x[0] == nome:
            return x
    return None


def _todos(no, nome):
    return [x for x in no if x.__class__ is list and x and x[0] == nome]


def _val(no, nome, padrao=None):
    x = _um(no, nome)
    return x[1] if x and len(x) > 1 and x[1].__class__ is str else padrao


def _num(no, nome, padrao=0.0):
    try:
        return float(_val(no, nome, padrao))
    except (TypeError, ValueError):
        return padrao


def _sim(no, nome):
    """(hide yes), (hide) ou a palavra solta hide."""
    x = _um(no, nome)
    return (len(x) < 2 or x[1] != "no") if x else nome in no[1:]


def _xy(no, nome):
    x = _um(no, nome)
    return (float(x[1]), -float(x[2])) if x else None


def _girar(x, y, graus, ox=0.0, oy=0.0):
    a = math.radians(graus)
    c, s = math.cos(a), math.sin(a)
    return ox + x * c - y * s, oy + x * s + y * c


def _arco3(a, m, b):
    """Arco por três pontos, como lista de pontos."""
    d = 2 * (a[0] * (m[1] - b[1]) + m[0] * (b[1] - a[1]) + b[0] * (a[1] - m[1]))
    if abs(d) < 1e-9:
        return [a, b]
    q = [p[0] ** 2 + p[1] ** 2 for p in (a, m, b)]
    cx = (q[0] * (m[1] - b[1]) + q[1] * (b[1] - a[1]) + q[2] * (a[1] - m[1])) / d
    cy = (q[0] * (b[0] - m[0]) + q[1] * (a[0] - b[0]) + q[2] * (m[0] - a[0])) / d
    horario = (m[0] - a[0]) * (b[1] - m[1]) - (m[1] - a[1]) * (b[0] - m[0]) < 0
    return [a] + _arco(*a, *b, cx, cy, horario)


def _pontos(no):
    p = _um(no, "pts")
    saida = []
    for x in p[1:] if p else ():
        if x[0] == "xy":
            saida.append((float(x[1]), -float(x[2])))
        elif x[0] == "arc":
            saida += _arco3(_xy(x, "start"), _xy(x, "mid"), _xy(x, "end"))
    return saida


def _traco(no):
    """(pontos, fechado, largura, cheio) de uma linha, arco, círculo, retângulo, polígono ou curva."""
    t = no[0].split("_", 1)[1]
    st = _um(no, "stroke")
    w = _num(st, "width") if st else _num(no, "width")
    f = _um(no, "fill")
    cheio = bool(f) and (f[1] in ("yes", "solid") if len(f) > 1 and f[1].__class__ is str else _val(f, "type") == "solid")
    if t == "line":
        return [_xy(no, "start"), _xy(no, "end")], False, w, False
    if t == "arc":
        if _um(no, "mid"):
            return _arco3(_xy(no, "start"), _xy(no, "mid"), _xy(no, "end")), False, w, False
        return [], False, w, False
    if t == "circle":
        c, e = _xy(no, "center"), _xy(no, "end")
        r = math.hypot(e[0] - c[0], e[1] - c[1])
        return [(c[0] + x, c[1] + y) for x, y in _circulo(2 * r, 40)], True, w, cheio
    if t == "rect":
        a, b = _xy(no, "start"), _xy(no, "end")
        r = _num(no, "radius")
        if r > 0:
            cx, cy = (a[0] + b[0]) / 2, (a[1] + b[1]) / 2
            return [(cx + x, cy + y) for x, y in _ret_redondo(abs(b[0] - a[0]), abs(b[1] - a[1]), r, 12)], True, w, cheio
        return [a, (b[0], a[1]), b, (a[0], b[1])], True, w, cheio
    if t == "poly":
        return _pontos(no), True, w, cheio or not f
    if t == "curve":
        p = _pontos(no)
        if len(p) != 4:
            return p, False, w, False
        return [tuple((1 - u) ** 3 * p[0][k] + 3 * u * (1 - u) ** 2 * p[1][k] + 3 * u * u * (1 - u) * p[2][k] + u ** 3 * p[3][k] for k in (0, 1)) for u in (i / 16 for i in range(17))], False, w, False
    return [], False, w, False


_letras = None


def _escrever(texto, x, y, graus, no):
    """Traços do texto da serigrafia. A letra é parecida com a do KiCad, não idêntica."""
    global _letras
    if _letras is None:
        with open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "letras.json"), encoding="utf-8") as f:
            _letras = json.load(f)
    ef = _um(no, "effects") or []
    fo = _um(ef, "font") or []
    tam = _um(fo, "size")
    h, w = (float(tam[1]), float(tam[2])) if tam else (1.0, 1.0)
    if h < 0.1:
        return [], 0
    esp = _num(fo, "thickness", 0.15)
    ju = _um(ef, "justify") or []
    espelho = -1 if "mirror" in ju else 1
    ky, kx = h / 21, w / 24
    texto = "".join(c for c in unicodedata.normalize("NFD", texto) if not unicodedata.combining(c))
    linhas = texto.split("\n")
    saida = []
    for n, li in enumerate(linhas):
        larg = sum(_letras.get(c, _letras["?"])[0] for c in li) * kx
        cx = 0 if "left" in ju else -larg if "right" in ju else -larg / 2
        total = (len(linhas) - 1) * h * 1.6
        base = -h if "top" in ju else total if "bottom" in ju else total / 2 - h / 2
        cy = base - n * h * 1.6
        for c in li:
            av, tr = _letras.get(c, _letras["?"])
            for t in tr:
                saida.append([_girar(espelho * (cx + px * kx), cy + py * ky, graus, x, y) for px, py in t])
            cx += av * kx
    return saida, esp


def ler_kicad(caminho) -> Placa:
    nome = os.path.basename(caminho)
    try:
        with open(caminho, encoding="utf-8", errors="replace") as f:
            texto = f.read()
    except OSError as e:
        raise ErroDeLeitura(T("Não foi possível abrir {0} ({1}).", nome, e.strerror)) from None
    if not texto.lstrip()[:11].startswith("(kicad_pcb"):
        raise ErroDeLeitura(T("{0} não é uma placa do KiCad 6 ou posterior. Abra no KiCad, salve novamente e abra o arquivo salvo.", nome))

    # tira antes o desenho de camadas que não interessam: em placas com logotipo ele é a maior parte do arquivo
    def filtra(m):
        c = _CAMADA.search(m.group(0))
        return m.group(0) if not c or c.group(1) in FICA else ""
    try:
        return _Kicad(arvore(_DESENHO.sub(filtra, texto)), caminho).montar()
    except ErroDeLeitura:
        raise
    except (ValueError, IndexError, TypeError, AttributeError) as e:
        import traceback
        traceback.print_exc()
        raise ErroDeLeitura(T("{0} está incompleto ou em um formato não suportado. Abra no KiCad, salve novamente e abra o arquivo salvo.", nome)) from e


def _nomes_padrao(r):
    """Até o KiCad 5 a pessoa podia rebatizar as camadas ("Dessus", "GND_2"): troca pelos nomes de fábrica. O número diz qual é qual."""
    troca = {}
    for x in (_um(r, "layers") or [])[1:]:
        if len(x) > 2 and x[0].isdigit() and int(x[0]) <= 31 and x[2] in ("signal", "power", "mixed", "jumper") and not x[1].endswith(".Cu"):
            troca[x[1]] = {0: "F.Cu", 31: "B.Cu"}.get(int(x[0]), f"In{x[0]}.Cu")
            x[1] = troca[x[1]]
    if not troca:
        return
    pilha = [r]
    while pilha:
        no = pilha.pop()
        if no and no[0] in ("layer", "layers"):
            no[1:] = [troca.get(c, c) if c.__class__ is str else c for c in no[1:]]
        pilha += [c for c in no if c.__class__ is list]


class _Kicad:
    def __init__(self, r, caminho):
        self.r, self.caminho, self.avisos = r, caminho, []
        _nomes_padrao(r)
        self.redes = {x[1]: x[2] for x in _todos(r, "net") if len(x) > 2}

    def _rede(self, no):
        x = _um(no, "net")
        if not x or len(x) < 2:
            return ""
        n = x[2] if len(x) > 2 else self.redes.get(x[1], "") if self.redes else x[1]
        return n.replace("{slash}", "/") if "{" in n else n

    def _cobres_de(self, no, nomes):
        """Camadas de cobre de um pad ou via."""
        x = _um(no, "layers")
        saida = []
        for c in x[1:] if x else ():
            if c in ("*.Cu", "F&B.Cu"):
                return list(nomes) if c == "*.Cu" else [nomes[0], nomes[-1]]
            if c in nomes:
                saida.append(c)
        return saida

    def montar(self):
        r = self.r
        ordem = [x[1] for x in (_um(r, "layers") or [])[1:] if x[1].endswith(".Cu")]
        # no KiCad 9 a de baixo vem com número 2; na lista ela tem de ser a última
        ordem = [c for c in ordem if c == "F.Cu"] + [c for c in ordem if c not in ("F.Cu", "B.Cu")] + [c for c in ordem if c == "B.Cu"]
        if not ordem:
            raise ErroDeLeitura(T("Esta placa não tem camada de cobre."))
        camadas, esp = self._empilhamento(ordem)
        trilhas, pads, malhas, furos, seri, tinta, pecas, borda = [], [], [], [], [], [], {}, []

        for s in _todos(r, "segment"):
            trilhas.append(Trilha(_val(s, "layer"), self._rede(s), *_xy(s, "start"), *_xy(s, "end"), _num(s, "width")))
        for s in _todos(r, "arc"):
            p, w, c, n = _arco3(_xy(s, "start"), _xy(s, "mid"), _xy(s, "end")), _num(s, "width"), _val(s, "layer"), self._rede(s)
            trilhas += [Trilha(c, n, *a, *b, w) for a, b in zip(p, p[1:])]
        for v in _todos(r, "via"):
            x, y = _xy(v, "at")
            pontas = [c for c in self._cobres_de(v, ordem)]
            i, j = (ordem.index(pontas[0]), ordem.index(pontas[-1])) if pontas else (0, len(ordem) - 1)
            forma = [(x + a, y + b) for a, b in _circulo(_num(v, "size"), 16)]
            n = self._rede(v)
            pads += [Pad(c, n, x, y, forma) for c in ordem[min(i, j):max(i, j) + 1]]
            furos.append(Furo(x, y, _num(v, "drill"), "VIA", n))
        versao = _num(r, "version")
        for z in _todos(r, "zone"):
            n = self._rede(z) or _val(z, "net_name") or ""
            # formato antigo da malha: a borda é um traço com esta largura, centrado no contorno gravado (mesma regra do KiCad)
            fio = 0.0 if versao >= 20250210 or "no" in (_um(z, "filled_areas_thickness") or ()) else _num(z, "min_thickness") / 2
            for f in _todos(z, "filled_polygon"):
                p = _pontos(f)
                if len(p) >= 3 and fio > 0.02:
                    c = _val(f, "layer") or _val(z, "layer")
                    malhas += [Malha(c, n, list(q.exterior.coords)[:-1], [list(b.coords)[:-1] for b in q.interiors]) for q in poligonos(_area(p).buffer(fio, quad_segs=3))]
                elif len(p) >= 3:
                    malhas.append(Malha(_val(f, "layer") or _val(z, "layer"), n, p))
        if any(_todos(z, "polygon") and not _um(z, "keepout") and not _um(z, "filled_polygon") and self._rede(z) for z in _todos(r, "zone")):
            self.avisos.append(T("Há plano de cobre não preenchido. No KiCad, pressione B e salve, para que o cobre apareça completo."))
        for g in r:
            if g.__class__ is list and g[0].startswith("gr_"):
                self._desenho(g, 0, 0, 0, seri, tinta, borda, {})
        for f in _todos(r, "footprint") + _todos(r, "module"):
            self._peca(f, ordem, pads, furos, pecas, seri, tinta, borda)
        contorno, recortes = self._contorno(borda, trilhas, pads)
        nome = os.path.splitext(os.path.basename(self.caminho))[0]
        if not trilhas and not pads:
            raise ErroDeLeitura(T("Esta placa ainda não tem trilhas nem componentes."))
        return Placa(nome, self.caminho, camadas, esp, contorno, trilhas, pads, malhas, furos, pecas, seri, self.avisos, recortes, tinta)

    def _empilhamento(self, ordem):
        total = _num(_um(self.r, "general") or [], "thickness", 1.6) or 1.6
        st = _um(_um(self.r, "setup") or [], "stackup")
        camadas = []
        for l in _todos(st, "layer") if st else ():
            t = (_val(l, "type") or "").lower()
            e = sum(float(x[1]) for x in _todos(l, "thickness"))
            if t == "copper":
                camadas.append(Camada(l[1], "cobre", e or 0.035))
            elif t in ("core", "prepreg"):
                camadas.append(Camada(l[1], "isolante", e, _num(l, "epsilon_r") or None, _val(l, "material") or ""))
        if [c.nome for c in camadas if c.tipo == "cobre"] != ordem:
            self.avisos.append(T("A placa não tem o empilhamento configurado: foram adotados cobre de 35 µm (1 oz) e FR4."))
            cu = 0.035
            iso = max(total - cu * len(ordem), 0.1) / max(len(ordem) - 1, 1)
            camadas = []
            for k, c in enumerate(ordem):
                if k:
                    camadas.append(Camada(f"isolante {k}", "isolante", iso, 4.5, "FR4"))
                camadas.append(Camada(c, "cobre", cu))
        return camadas, total

    @staticmethod
    def _desenho(g, x0, y0, rot, seri, tinta, borda, troca, gira=0.0):
        c = _val(g, "layer")
        if c not in ("F.SilkS", "B.SilkS", "Edge.Cuts"):
            return
        lado = "base" if c == "B.SilkS" else "topo"
        if g[0] in ("gr_text", "fp_text", "property"):
            if c == "Edge.Cuts" or _sim(g, "hide") or _sim(_um(g, "effects") or ["x"], "hide"):
                return
            t = g[1] if g[0] == "gr_text" else g[2]
            for a, b in troca.items():
                t = t.replace(a, b)
            at = _um(g, "at")
            x, y = _girar(float(at[1]), -float(at[2]), rot, x0, y0)
            tr, esp = _escrever(t, x, y, (float(at[3]) if len(at) > 3 and at[3].__class__ is str and at[3] != "unlocked" else 0.0) + gira, g)
            seri += [(lado, max(esp, 0.08), p) for p in tr if len(p) > 1]
            return
        if g[0].split("_", 1)[1] not in ("line", "arc", "circle", "rect", "poly", "curve"):
            return
        pts, fecha, w, cheio = _traco(g)
        if len(pts) < 2:
            return
        pts = [_girar(x, y, rot, x0, y0) for x, y in pts]
        if fecha:
            pts.append(pts[0])
        if c == "Edge.Cuts":
            borda.append(pts)
        elif cheio and len(pts) > 3:
            tinta.append((lado, pts[:-1]))
        elif w > 0:
            seri.append((lado, max(w, 0.05), pts))

    def _peca(self, f, ordem, pads, furos, pecas, seri, tinta, borda):
        at, gira = _um(f, "at"), 0.0
        tr = _um(f, "transform")
        if tr:              # KiCad 11: posição e giro em bloco próprio, e o giro dos textos passou a ser relativo à peça
            d, gira = _um(tr, "translate") or ["", "0", "0"], _num(tr, "rotate")
            at, es = ["at", d[1], d[2], str(gira)], _um(tr, "scale") or ["", "1", "1"]
            if any(abs(float(q) - 1) > 1e-6 for q in es[1:3]):
                self.avisos.append(T("Há componente com escala alterada na placa: as medidas dele aparecem no tamanho original."))
        at = at or ["at", "0", "0"]
        x0, y0, rot = float(at[1]), -float(at[2]), float(at[3]) if len(at) > 3 else 0.0
        prop = {p[1]: p[2] for p in _todos(f, "property") if len(p) > 2 and p[2].__class__ is str}
        for t in _todos(f, "fp_text"):
            if t[1] in ("reference", "value"):
                prop.setdefault(t[1].capitalize(), t[2])
        ref, valor = prop.get("Reference", ""), prop.get("Value", "")
        enc = f[1].split(":", 1)[-1]
        troca = {"${REFERENCE}": ref, "${VALUE}": valor, "%R": ref, "%V": valor}
        lado = "base" if _val(f, "layer") == "B.Cu" else "topo"
        for g in f:
            if g.__class__ is list and (g[0].startswith("fp_") or g[0] == "property"):
                self._desenho(g, x0, y0, rot, seri, tinta, borda, troca, gira)
        ligados, nomes = {}, {}
        chave = ref
        meus = [p for p in _todos(f, "pad")]
        com_cobre = any(self._cobres_de(p, ordem) and p[2] != "np_thru_hole" for p in meus)
        if ref in pecas and com_cobre:
            k = 2
            while f"{ref}#{k}" in pecas:
                k += 1
            chave = f"{ref}#{k}"
        for p in meus:
            pat = _um(p, "at")
            px, py = _girar(float(pat[1]), -float(pat[2]), rot, x0, y0)
            prot = float(pat[3]) if len(pat) > 3 else 0.0
            dr = _um(p, "drill")
            if dr:
                ds = [float(x) for x in dr[1:] if x.__class__ is str and x != "oval"]
                if ds:
                    tipo = "NONPLATED" if p[2] == "np_thru_hole" else "RASGO" if "oval" in dr and len(ds) > 1 and abs(ds[0] - ds[1]) > .01 else "PLATED"
                    furos.append(Furo(px, py, min(ds), tipo, self._rede(p)))
            cam = [] if p[2] == "np_thru_hole" else self._cobres_de(p, ordem)
            if not cam:
                continue
            n = self._rede(p)
            de = _um(dr, "offset") if dr else None
            ox, oy = (float(de[1]), -float(de[2])) if de else (0.0, 0.0)
            for forma in self._formas(p):
                pts = [_girar(a + ox, b + oy, prot, px, py) for a, b in forma]
                pads += [Pad(c, n, px, py, pts, chave, p[1]) for c in cam]
            if p[1]:
                ligados.setdefault(p[1], n)
                nome = (_val(p, "pinfunction") or "").removesuffix(f"_{p[1]}")
                if nome and nome not in (p[1], "~"):
                    nomes[p[1]] = nome
        if not com_cobre and (ref in pecas or not ref):
            return
        fab = []
        for g in f:
            if g.__class__ is list and g[0] in ("fp_line", "fp_rect", "fp_circle", "fp_poly", "fp_arc") and (_val(g, "layer") or "").endswith(".Fab"):
                fab += _traco(g)[0]
        corpo = []
        if fab:
            a, b, c, d = min(x for x, _ in fab), min(y for _, y in fab), max(x for x, _ in fab), max(y for _, y in fab)
            corpo = [_girar(x, y, rot, x0, y0) for x, y in ((a, b), (c, b), (c, d), (a, d))]
        attr = _um(f, "attr") or []
        pecas[chave] = Peca(chave, valor, enc, prop.get("Description", _val(f, "descr") or ""), x0, y0, rot, lado, corpo, ligados, "dnp" not in attr, self._modelos(f), nomes)

    @staticmethod
    def _modelos(f):
        def tres(m, nome, padrao):
            x = _um(_um(m, nome) or [], "xyz")
            return [float(v) for v in x[1:4]] if x and len(x) > 3 else [padrao] * 3
        saida = []
        for m in _todos(f, "model"):
            if _sim(m, "hide"):
                continue
            # no KiCad 5 o deslocamento vinha em polegadas, com o nome "at"
            d = tres(m, "offset", 0.0) if _um(m, "offset") or not _um(m, "at") else [25.4 * v for v in tres(m, "at", 0.0)]
            saida.append((m[1], d, tres(m, "scale", 1.0), tres(m, "rotate", 0.0)))
        return saida

    @staticmethod
    def _formas(p):
        """Contornos do pad na posição zero, sem rotação."""
        t = p[3]
        s = _um(p, "size")
        w, h = float(s[1]), float(s[2])
        if t == "circle":
            return [_circulo(w, 20)]
        if t == "oval":
            return [_ret_redondo(w, h, min(w, h) / 2, 6)]
        if t == "roundrect":
            ch = _um(p, "chamfer")
            k = _num(p, "chamfer_ratio") * min(w, h)
            if ch and k > 0:
                a, b = w / 2, h / 2
                c = set(ch[1:])
                pts = []
                for nome, q in (("bottom_right", [(a - k, -b), (a, -b + k)]), ("top_right", [(a, b - k), (a - k, b)]), ("top_left", [(-a + k, b), (-a, b - k)]), ("bottom_left", [(-a, -b + k), (-a + k, -b)])):
                    canto = {"bottom_right": (a, -b), "top_right": (a, b), "top_left": (-a, b), "bottom_left": (-a, -b)}[nome]
                    pts += q if nome in c else [canto]
                return [pts]
            return [_ret_redondo(w, h, _num(p, "roundrect_rratio", 0.25) * min(w, h))]
        if t == "trapezoid":
            d = _um(p, "rect_delta")
            dh, dw = (float(d[1]) / 2, float(d[2]) / 2) if d else (0, 0)
            a, b = w / 2, h / 2
            return [[(-a - dw, -b - dh), (a + dw, -b + dh), (a - dw, b - dh), (-a + dw, b + dh)]]
        if t == "custom":
            an = _val(_um(p, "options") or [], "anchor", "circle")
            saida = [_ret_redondo(w, h, 0) if an == "rect" else _circulo(w, 16)]
            for g in (_um(p, "primitives") or [])[1:]:
                if g.__class__ is not list:
                    continue
                pts, _, lw, cheio = _traco(g)
                if len(pts) >= 3 and (cheio or g[0] == "gr_poly"):
                    saida.append(pts)
                elif len(pts) >= 2 and lw > 0:
                    from shapely.geometry import LineString
                    saida.append(list(LineString(pts).buffer(lw / 2, quad_segs=4).exterior.coords)[:-1])
            return saida
        return [_ret_redondo(w, h, 0)]

    def _contorno(self, borda, trilhas, pads):
        """Emenda as linhas de Edge.Cuts em laços. O maior é a placa; os de dentro são recortes."""
        from shapely.geometry import Polygon
        lacos, abertas = [], []
        perto = lambda a, b: math.hypot(a[0] - b[0], a[1] - b[1]) < 0.03
        for p in borda:
            (lacos if len(p) > 3 and perto(p[0], p[-1]) else abertas).append(list(p))
        while abertas:
            c = abertas.pop()
            achou = True
            while achou and not perto(c[0], c[-1]):
                achou = False
                for i, p in enumerate(abertas):
                    if perto(p[0], c[-1]) or perto(p[-1], c[-1]):
                        c += (p if perto(p[0], c[-1]) else p[::-1])[1:]
                        abertas.pop(i)
                        achou = True
                        break
            if len(c) > 3 and perto(c[0], c[-1]):
                lacos.append(c)
        areas = sorted((Polygon(l).buffer(0) for l in lacos), key=lambda a: -a.area)
        areas = [a for a in areas if a.geom_type == "Polygon" and a.area > 0.01]
        if areas:
            return list(areas[0].exterior.coords)[:-1], [list(a.exterior.coords)[:-1] for a in areas[1:] if areas[0].contains(a.representative_point())]
        self.avisos.append(T("O contorno da placa (Edge.Cuts) não é fechado: foi adotado um retângulo em torno do cobre."))
        xs = [t.x1 for t in trilhas] + [p.x for p in pads]
        ys = [t.y1 for t in trilhas] + [p.y for p in pads]
        if not xs:
            return [], []
        a, b, c, d = min(xs) - 2, min(ys) - 2, max(xs) + 2, max(ys) + 2
        return [(a, b), (c, b), (c, d), (a, d)], []
