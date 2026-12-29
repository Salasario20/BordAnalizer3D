"""Lê o esquema elétrico e diz a que rede e a que componente da placa cada desenho pertence. Só leitura.

Lê direto: KiCad 6 em diante (.kicad_sch), Altium (.SchDoc) e Eagle 6 em diante e Fusion (.sch).

A ligação entre o esquema e a placa não depende do nome das redes, que cada programa forma de um jeito. As linhas que se
tocam viram um grupo; o grupo alcança pinos; e o pino está na placa, com a rede dele. A rede do grupo é a da maioria dos pinos.
"""
from __future__ import annotations

import glob
import math
import os
import re
import traceback
from collections import Counter

from .idioma import T
from .ipc2581 import ErroDeLeitura
from .kicad_pcb import _arco3, _num, _sim, _todos, _um, _val
from .nucleo import arvore

FILTRO = "Esquemas (*.kicad_sch *.SchDoc *.PrjPcb *.sch);;Todos (*)"
MAX_FOLHAS = 200


# ---------- o desenho, igual para todos os programas ----------
class _Uniao:
    """Conjuntos que se juntam (união e busca)."""

    def __init__(self):
        self.pai = {}

    def raiz(self, x):
        p = self.pai
        p.setdefault(x, x)
        while p[x] != x:
            p[x] = p[p[x]]
            x = p[x]
        return x

    def junta(self, a, b):
        a, b = self.raiz(a), self.raiz(b)
        if a != b:
            self.pai[b] = a


def _p(pts):
    return [round(v, 3) for q in pts for v in q[:2]]


def linha(cor, larg, pts, fecha=False, cheio=0):
    return ["l", cor, round(larg, 3), _p(pts), int(fecha), cheio]


def circulo(cor, larg, x, y, r, cheio=0):
    return ["c", cor, round(larg, 3), round(x, 3), round(y, 3), round(r, 3), cheio]


def texto(cor, x, y, rot, tam, h, v, t, forte=0):
    """h: -1 começa no ponto, 0 centro, 1 termina no ponto. v: 1 apoiado no ponto, 0 meio, -1 pendurado."""
    return ["t", cor, round(x, 3), round(y, 3), rot, round(tam, 3), h, v, t, forte]


def bandeira(cor, x, y, sentido, tam, forma, t):
    """Etiqueta com contorno. `sentido`: 0 direita, 1 cima, 2 esquerda, 3 baixo."""
    return ["b", cor, round(x, 3), round(y, 3), sentido, round(tam, 3), forma, t]


def orientar(fx, fy, cx, cy, h, v):
    """Texto girado ou espelhado junto com o símbolo continua legível: em pé ou deitado, nunca de cabeça para baixo.
    (fx, fy) é o sentido da leitura e (cx, cy) o do alto da letra, depois do giro, com Y para baixo."""
    if abs(fx) >= abs(fy):
        return 0, h if fx >= 0 else -h, v if cy <= 0 else -v
    return 90, h if fy <= 0 else -h, v if cx <= 0 else -v


class Folha:
    def __init__(self, nome, caixa=None):
        self.nome, self.caixa = nome, caixa
        self.livres, self.pecas, self.fios, self.filhas = [], [], [], []

    def peca(self, ref, valor=""):
        p = dict(ref=ref, valor=valor, prims=[], pinos=[])
        self.pecas.append(p)
        return p

    def fio(self, no, *prims):
        self.fios.append((no, list(prims)))


def _limites(prims, com_texto=False):
    xs, ys = [], []
    for q in prims:
        if q[0] == "l":
            xs += q[3][::2]
            ys += q[3][1::2]
        elif q[0] == "c":
            xs += [q[3] - q[5], q[3] + q[5]]
            ys += [q[4] - q[5], q[4] + q[5]]
        elif q[0] == "i":
            xs += [q[1], q[1] + q[3]]
            ys += [q[2], q[2] + q[4]]
        elif com_texto:
            xs.append(q[2])
            ys.append(q[3])
    return [min(xs), min(ys), max(xs), max(ys)] if xs else None


class Esquema:
    """Folhas prontas e a união dos pontos ligados. `montar` cruza com a placa."""

    def __init__(self, arquivos):
        self.arquivos, self.folhas, self.u, self.nomes = list(arquivos), [], _Uniao(), {}

    def rotulo(self, no, nome, forca):
        """Nome que aparece no esquema para esse ponto; o mais forte vale."""
        if nome and (no not in self.nomes or forca > self.nomes[no][0]):
            self.nomes[no] = (forca, nome)

    def montar(self, placa):
        def da_placa(ref, num):
            p = placa.pecas.get(ref)
            if not p:
                return None
            r = p.pinos.get(num)
            if r is None:
                r = next((q.rede for q in placa.pads_de(ref, num)), None)
            return r

        votos, nomes, pinos = {}, {}, []
        for f in self.folhas:
            for p in f.pecas:
                for x, y, num, no, xc, yc in p["pinos"]:
                    if no is None:
                        continue
                    r = self.u.raiz(no)
                    for n in num:
                        rede = da_placa(p["ref"], n)
                        if rede and not rede.lower().startswith("unconnected"):
                            votos.setdefault(r, Counter())[rede] += 1
                            pinos.append((r, p["ref"], n, rede))
        for no, (forca, nome) in self.nomes.items():
            r = self.u.raiz(no)
            if r not in nomes or forca > nomes[r][0]:
                nomes[r] = (forca, nome)
        redes = set(placa.redes)
        # sem pino da placa (ponto de teste, etiqueta solta), vale o nome, se a placa tiver um igual
        por_nome = {}
        for n in redes:
            por_nome.setdefault(n.rsplit("/", 1)[-1], []).append(n)

        def rede_de(no):
            r = self.u.raiz(no)
            if r in votos:
                return votos[r].most_common(1)[0][0]
            n = nomes.get(r, (0, ""))[1]
            c = por_nome.get(n, [])
            return n if n in redes else c[0] if len(c) == 1 else ""

        trocados = sorted({(ref, n, rede, votos[r].most_common(1)[0][0]) for r, ref, n, rede in pinos if votos[r].most_common(1)[0][0] != rede})
        folhas = []
        for f in self.folhas:
            grupos = {}
            for no, prims in f.fios:
                r = self.u.raiz(no) if no is not None else None
                grupos.setdefault(r, []).extend(prims)
            pecas = []
            for p in f.pecas:
                c = _limites(p["prims"]) or _limites([texto("", x, y, 0, 1, 0, 0, "") for x, y, *_ in p["pinos"]] + p["prims"], True)
                if c:
                    pecas.append(dict(r=p["ref"] if p["ref"] in placa.pecas else "", s=p["ref"], v=p["valor"], c=[round(v, 3) for v in c], p=p["prims"],
                                      n=[[round(x, 3), round(y, 3), ", ".join(num), rede_de(no) if no is not None else "", round(xc, 3), round(yc, 3)] for x, y, num, no, xc, yc in p["pinos"]]))
            tudo = f.livres + [q for g in grupos.values() for q in g] + [q for p in f.pecas for q in p["prims"]]
            d = _limites(tudo, True)
            c = f.caixa or ([d[0] - 8, d[1] - 8, d[2] + 8, d[3] + 8] if d else [0, 0, 297, 210])
            if d:
                c = [min(c[0], d[0] - 2), min(c[1], d[1] - 2), max(c[2], d[2] + 2), max(c[3], d[3] + 2)]
            uso = _limites([q for q in tudo if q[1] != "moldura"], True) or c           # onde há desenho: a folha costuma ter muita área vazia
            uso = [max(c[0], uso[0] - 6), max(c[1], uso[1] - 6), min(c[2], uso[2] + 6), min(c[3], uso[3] + 6)]
            folhas.append(dict(uso=[round(v, 2) for v in uso], nome=f.nome, caixa=[round(v, 2) for v in c], livres=f.livres, pecas=pecas, filhas=[[i, *map(lambda v: round(v, 2), q)] for i, q in f.filhas],
                               redes=[dict(n=rede_de(r) if r is not None else "", t=nomes.get(r, (0, ""))[1] if r is not None else "", p=g) for r, g in grupos.items()]))
        nomes_pinos = {}
        for f in self.folhas:
            for p in f.pecas:
                if p["ref"] in placa.pecas and p.get("nomes"):
                    nomes_pinos.setdefault(p["ref"], {}).update(p["nomes"])
        com_pino = {p["ref"] for f in self.folhas for p in f.pecas if p["pinos"] and p["ref"] and p.get("na_placa", True)}
        na_placa = {r for r, p in placa.pecas.items() if p.pinos and "#" not in r}
        dif = dict(so_esquema=sorted(com_pino - set(placa.pecas), key=_ordem), so_placa=sorted(na_placa - {p["ref"] for f in self.folhas for p in f.pecas}, key=_ordem),
                   pinos=[dict(ref=a, pino=b, placa=c, esquema=d) for a, b, c, d in trocados[:200]])
        return dict(folhas=folhas, arquivo=os.path.basename(self.arquivos[0]), diferencas=dif, comuns=len(com_pino & set(placa.pecas)), nomes_pinos=nomes_pinos,
                    # de outro projeto: a maioria das peças não está na placa, ou os pinos levam a redes que não combinam
                    estranho=2 * len(com_pino & set(placa.pecas)) < len(com_pino) or not com_pino or len(trocados) > .3 * max(len(pinos), 1))


def _ordem(t):
    return [int(x) if x.isdigit() else x for x in re.split(r"(\d+)", t)]


# ---------- KiCad ----------
PAPEL = {"A5": (210, 148), "A4": (297, 210), "A3": (420, 297), "A2": (594, 420), "A1": (841, 594), "A0": (1189, 841), "A": (279.4, 215.9), "B": (431.8, 279.4), "C": (558.8, 431.8),
         "D": (863.6, 558.8), "E": (1117.6, 863.6), "USLetter": (279.4, 215.9), "USLegal": (355.6, 215.9), "USLedger": (431.8, 279.4)}
FINA = 0.1524
ESCAPE = {"slash": "/", "backslash": "\\", "lt": "<", "gt": ">", "colon": ":", "dblquote": '"', "space": " ", "return": " ", "tab": " ", "lbrace": "{", "rbrace": "}", "brace": "{"}


def _limpo(t):
    return re.sub(r"\{(\w+)\}", lambda m: ESCAPE.get(m.group(1), m.group(0)), t) if "{" in t else t


def _nome_rede(t):
    """Nome sem a marcação de barra: ~{RESET} -> RESET só para comparar; a tela mostra a barra."""
    return _limpo(t)


def _pt(no, nome):
    x = _um(no, nome)
    return (float(x[1]), float(x[2])) if x else (0.0, 0.0)


def _pts(no):
    p = _um(no, "pts")
    return [(float(x[1]), float(x[2])) for x in p[1:] if x[0] == "xy"] if p else []


def _cor(no, padrao):
    """Cor própria do objeto; tudo zero é a cor do tema."""
    c = _um(no, "color") if no else None
    try:
        r, g, b = (int(float(v)) for v in c[1:4])
        a = float(c[4]) if len(c) > 4 else 1.0
    except (TypeError, ValueError, IndexError):
        return padrao
    if a <= 0 or (r, g, b, a) == (0, 0, 0, 0):
        return padrao
    return f"#{r:02x}{g:02x}{b:02x}" + (f"{round(a * 255):02x}" if a < 1 else "")


def _traco(no):
    s = _um(no, "stroke") or []
    return _num(s, "width") or FINA, s


def _cheio(no, corpo):
    f = _um(no, "fill")
    t = _val(f, "type", "none") if f else "none"
    if t == "background":
        return "miolo"
    if t == "outline":
        return corpo
    if t == "color" or f and _um(f, "color"):
        return _cor(f, 0)
    return 0


def _letra(no, padrao=1.27):
    """(tamanho, h, v, negrito, cor, escondido)."""
    e = _um(no, "effects") or []
    f, j = _um(e, "font") or [], (_um(e, "justify") or [])[1:]
    s = _um(f, "size")
    return (float(s[1]) if s else padrao), -1 if "left" in j else 1 if "right" in j else 0, 1 if "bottom" in j else -1 if "top" in j else 0, int(_sim(f, "bold")), _cor(f, None), _sim(no, "hide") or _sim(e, "hide")


def _figura(g, m, corpo):
    """Forma de um símbolo ou da folha. `m` leva o ponto do arquivo para a folha."""
    t = g[0]
    if t not in ("polyline", "rectangle", "circle", "arc", "bezier"):
        return None
    w, s = _traco(g)
    cor, ch = _cor(s, corpo), _cheio(g, corpo)
    if t == "polyline":
        p = _pts(g)
        return linha(cor, w, [m(*q) for q in p], len(p) > 2 and p[0] == p[-1], ch) if len(p) > 1 else None
    if t == "rectangle":
        a, b = _pt(g, "start"), _pt(g, "end")
        return linha(cor, w, [m(*a), m(b[0], a[1]), m(*b), m(a[0], b[1])], True, ch)
    if t == "circle":
        c = m(*_pt(g, "center"))
        return circulo(cor, w, *c, _num(g, "radius"), ch)
    if t == "arc":
        if _um(g, "mid"):
            p = _arco3(_pt(g, "start"), _pt(g, "mid"), _pt(g, "end"))
        else:
            p = [_pt(g, "start"), _pt(g, "end")]
        return linha(cor, w, [m(*q) for q in p], False, ch)
    p = _pts(g)
    if len(p) != 4:
        return None
    return linha(cor, w, [m(*(sum(k * q[i] for k, q in zip(((1 - u) ** 3, 3 * u * (1 - u) ** 2, 3 * u * u * (1 - u), u ** 3), p)) for i in (0, 1))) for u in (i / 16 for i in range(17))], False, ch)


class _KicadSch:
    def __init__(self, raiz):
        self.raiz, self.pasta = raiz, os.path.dirname(raiz)
        self.lidos, self.e = {}, Esquema([])
        self.refs6 = {}

    def ler(self, caminho):
        if caminho not in self.lidos:
            nome = os.path.basename(caminho)
            try:
                with open(caminho, encoding="utf-8", errors="replace") as f:
                    t = f.read()
            except OSError as e:
                raise ErroDeLeitura(T("Não foi possível abrir {0} ({1}).", nome, e.strerror)) from None
            if t.lstrip().startswith("EESchema"):
                raise ErroDeLeitura(T("O esquema {0} é do KiCad 5 ou anterior. Abra no KiCad atual e salve novamente.", nome))
            try:
                r = arvore(t)
            except ValueError as e:
                raise ErroDeLeitura(T("O esquema {0} está incompleto ({1}).", nome, e)) from None
            if not r or r[0] != "kicad_sch":
                raise ErroDeLeitura(T("{0} não é um esquema do KiCad.", nome))
            self.lidos[caminho] = r
            self.e.arquivos.append(caminho)
        return self.lidos[caminho]

    def montar(self):
        r = self.ler(self.raiz)
        for p in _todos(_um(r, "symbol_instances") or [], "path"):
            self.refs6[p[1]] = (_val(p, "reference", ""), int(_num(p, "unit", 1)))
        self.folha(self.raiz, "/" + _val(r, "uuid", ""), "", os.path.splitext(os.path.basename(self.raiz))[0], ())
        return self.e

    def folha(self, caminho, longo, curto, nome, acima):
        """Uma folha para cada vez que o arquivo é usado. `longo` é o caminho do KiCad 7 em diante, `curto` o do 6."""
        r, i = self.ler(caminho), len(self.e.folhas)
        pap = _um(r, "paper") or ["", "A4"]
        if pap[1] == "User" and len(pap) > 3:
            w, h = float(pap[2]), float(pap[3])
        else:
            w, h = PAPEL.get(pap[1], (297, 210))
        if "portrait" in pap:
            w, h = h, w
        f = Folha(nome, [0, 0, w, h])
        self.e.folhas.append(f)
        self.moldura(f, r, w, h)
        libs = {s[1]: s for s in _todos(_um(r, "lib_symbols") or [], "symbol")}
        P = lambda x, y: (i, round(x * 1000), round(y * 1000))
        u, fios, buses = self.e.u, [], []
        igual = lambda x, y: (x, y)
        for q in r:
            if q.__class__ is not list:
                continue
            t = q[0]
            if t in ("wire", "bus"):
                p = _pts(q)
                if len(p) < 2:
                    continue
                w, s = _traco(q)
                if t == "bus":
                    buses.append(p)
                    f.fio(None, linha(_cor(s, "barramento"), max(w, 0.3), p))
                    continue
                fios.append((p[0], p[-1]))
                u.junta(P(*p[0]), P(*p[-1]))
                f.fio(P(*p[0]), linha(_cor(s, "fio"), w, p))
            elif t == "bus_entry":
                a, d = _pt(q, "at"), _pt(q, "size")
                b = (a[0] + d[0], a[1] + d[1])
                u.junta(P(*a), P(*b))
                f.fio(P(*a), linha("fio", FINA, [a, b]))
        no_fio = lambda x, y: [a for a, b in fios if _sobre(x, y, a, b)]
        no_bus = lambda x, y: any(_sobre(x, y, a, b) for p in buses for a, b in zip(p, p[1:]))
        for q in _todos(r, "junction"):
            x, y = _pt(q, "at")
            for a in no_fio(x, y):
                u.junta(P(*a), P(x, y))
            if not no_bus(x, y):
                f.fio(P(x, y), circulo(_cor(q, "fio"), 0, x, y, (_num(q, "diameter") or 0.9144) / 2, _cor(q, "fio")))
        for q in _todos(r, "no_connect"):
            x, y = _pt(q, "at")
            f.livres += [linha("nc", FINA, [(x - .635, y - .635), (x + .635, y + .635)]), linha("nc", FINA, [(x - .635, y + .635), (x + .635, y - .635)])]
        for t in ("label", "global_label", "hierarchical_label"):
            for q in _todos(r, t):
                self.etiqueta(f, i, q, t, P, no_fio, no_bus)
        for q in r:
            if q.__class__ is not list:
                continue
            if q[0] in ("text", "text_box"):
                self.nota(f, q, nome)
            elif q[0] == "image":
                f.livres += _imagem(q)
            elif q[0] == "symbol":
                self.simbolo(f, i, q, libs, P, longo, curto)
            else:
                g = _figura(q, igual, "nota")
                if g:
                    f.livres.append(g)
        for q in _todos(r, "sheet"):
            self.filha(f, i, q, P, no_fio, caminho, longo, curto, nome, acima + (caminho,))

    @staticmethod
    def moldura(f, r, w, h):
        t = _um(r, "title_block") or []
        f.livres.append(linha("moldura", 0.15, [(10, 10), (w - 10, 10), (w - 10, h - 10), (10, h - 10)], True))
        x, y = w - 118, h - 34
        cs = [(_val(t, "title", ""), 2.4, 1), (_val(t, "company", ""), 1.6, 0), (" · ".join(v for v in (f.nome, _val(t, "date", ""), _val(t, "rev", "") and "Rev " + _val(t, "rev", "")) if v), 1.6, 0)]
        cs = [c for c in cs if c[0]]
        f.livres.append(linha("moldura", 0.15, [(x, h - 10), (x, y), (w - 10, y)]))
        for k, (s, tam, forte) in enumerate(cs):
            f.livres.append(texto("moldura", x + 4, y + 7 + k * 6, 0, tam, -1, 0, s, forte))

    def etiqueta(self, f, i, q, tipo, P, no_fio, no_bus):
        at, nome = _um(q, "at"), q[1]
        x, y, ang = float(at[1]), float(at[2]), float(at[3]) if len(at) > 3 else 0.0
        tam, h, v, forte, cor, _ = _letra(q)
        n, no = _nome_rede(nome), P(x, y)
        for a in no_fio(x, y):
            self.e.u.junta(no, P(*a))
        barra = no_bus(x, y) and not no_fio(x, y)
        if not barra:
            self.e.u.junta(no, {"label": ("local", i), "global_label": ("global",), "hierarchical_label": ("hier", i)}[tipo] + (n,))
            if tipo != "label":
                self.e.u.junta(no, ("local", i, n))          # na mesma folha, a etiqueta local de mesmo nome é a mesma rede
            self.e.rotulo(no, n, {"label": 2, "global_label": 4, "hierarchical_label": 3}[tipo])
        if tipo == "label":
            em_pe = round(ang / 90) % 2
            pr = texto(cor or "rotulo", x - (.35 if em_pe else 0), y - (0 if em_pe else .35), 90 if em_pe else 0, tam, h or -1, 1, nome, forte)
        else:
            pr = bandeira(cor or ("global" if tipo == "global_label" else "hier"), x, y, round(ang / 90) % 4, tam, ("g:" if tipo == "global_label" else "h:") + _val(q, "shape", "input"), nome)
        f.fio(None if barra else no, pr)

    def nota(self, f, q, nome_folha):
        at = _um(q, "at") or ["", "0", "0"]
        x, y, ang = float(at[1]), float(at[2]), float(at[3]) if len(at) > 3 else 0.0
        tam, h, v, forte, cor, esc = _letra(q)
        if esc:
            return
        t = _limpo(q[1]).replace("\\n", "\n").replace("${SHEETNAME}", nome_folha)
        if q[0] == "text_box":
            s = _pt(q, "size")
            w, st = _traco(q)
            f.livres.append(linha(_cor(st, "nota"), w, [(x, y), (x + s[0], y), (x + s[0], y + s[1]), (x, y + s[1])], True, _cheio(q, "nota")))
            x, y = {-1: x + 1, 0: x + s[0] / 2, 1: x + s[0] - 1}[h], {-1: y + 1, 0: y + s[1] / 2, 1: y + s[1] - 1}[v]
            ang = 0
        a = math.radians(ang)
        rot, h, v = orientar(math.cos(a), -math.sin(a), -math.sin(a), -math.cos(a), h, v)
        f.livres += _paragrafo(cor or "nota", x, y, rot, tam, h, v, t, forte)

    def simbolo(self, f, i, q, libs, P, longo, curto):
        at = _um(q, "at") or ["", "0", "0"]
        x0, y0, ang = float(at[1]), float(at[2]), float(at[3]) if len(at) > 3 else 0.0
        a, c, s, d = {0: (1, 0, 0, 1), 1: (0, 1, -1, 0), 2: (-1, 0, 0, -1), 3: (0, -1, 1, 0)}[round(ang / 90) % 4]     # com Y para baixo
        esp = _um(q, "mirror") or []
        if "x" in esp:
            s, d = -s, -d
        if "y" in esp:
            a, c = -a, -c
        vira = lambda x, y: (a * x + c * y, s * x + d * y)                        # só o giro
        m = lambda x, y: (x0 + a * x - c * y, y0 + s * x - d * y)                 # ponto da biblioteca (Y para cima) na folha
        prop = {p[1]: p for p in _todos(q, "property") if len(p) > 2}
        ref, uni = prop["Reference"][2] if "Reference" in prop else "", int(_num(q, "unit", 1))
        valor = prop["Value"][2] if "Value" in prop else ""
        k6 = f"{curto}/{_val(q, 'uuid', '')}"
        if k6 in self.refs6:
            ref, uni = self.refs6[k6][0] or ref, self.refs6[k6][1]
        for pr in _todos(_um(q, "instances") or [], "project"):
            for c7 in _todos(pr, "path"):
                if c7[1] == longo:
                    ref, uni = _val(c7, "reference", ref), int(_num(c7, "unit", uni))
        lib = libs.get(_val(q, "lib_name") or "") or libs.get(_val(q, "lib_id", ""))
        estilo = int(_num(q, "body_style", 0) or _num(q, "convert", 1) or 1)
        forca = _um(lib, "power") if lib else None
        p = f.peca("" if forca or ref.startswith("#") else ref, valor)
        p["na_placa"] = _val(q, "on_board", "yes") != "no"
        dono = p["prims"]
        multi = 0
        if lib:
            pn, pnum = _um(lib, "pin_names"), _um(lib, "pin_numbers")
            afasta = _num(pn, "offset", 0.508) if pn else 0.508
            sem_nome, sem_num = bool(pn) and _sim(pn, "hide"), bool(pnum) and _sim(pnum, "hide")
            alt = {b[1]: _val(b, "alternate") for b in _todos(q, "pin") if len(b) > 1 and _val(b, "alternate")}
            depois = []
            for sub in _todos(lib, "symbol"):
                g = re.match(r".*_(\d+)_(\d+)$", sub[1])
                n, e = (int(g.group(1)), int(g.group(2))) if g else (0, 0)
                multi = max(multi, n)
                if n not in (0, uni) or e not in (0, estilo):
                    continue
                for g in sub[2:]:
                    if g.__class__ is not list:
                        continue
                    if g[0] == "pin":
                        self.pino(g, m, vira, P, p, depois, afasta, sem_nome, sem_num, alt, forca, valor, i)
                    elif g[0] == "text":
                        ta = _um(g, "at")
                        tam, h, v, forte, cor, esc = _letra(g)
                        if not esc:
                            an = math.radians(float(ta[3]) / (10 if abs(float(ta[3])) > 360 else 1) if len(ta) > 3 else 0)
                            r = orientar(*vira(math.cos(an), -math.sin(an)), *vira(-math.sin(an), -math.cos(an)), h, v)
                            depois += _paragrafo(cor or "corpo", *m(float(ta[1]), float(ta[2])), r[0], tam, r[1], r[2], _limpo(g[1]), forte)
                    else:
                        fig = _figura(g, m, "corpo")
                        if fig:
                            dono.append(fig)
            # fundo primeiro: o preenchimento não pode cobrir os traços nem os nomes
            dono.sort(key=lambda z: 0 if z[-1] == "miolo" else 1)
            dono += depois
        else:
            dono += [linha("corpo", FINA, [(x0 - 2.5, y0 - 2.5), (x0 + 2.5, y0 - 2.5), (x0 + 2.5, y0 + 2.5), (x0 - 2.5, y0 + 2.5)], True)]
        letra = (chr(64 + uni) if uni <= 26 else str(uni)) if multi > 1 else ""
        for nome, b in prop.items():
            tam, h, v, forte, cor, esc = _letra(b)
            t = ref + letra if nome == "Reference" else b[2]
            if esc or not t or t == "~" or nome == "Reference" and t.startswith("#"):
                continue
            t = _limpo(t).replace("${REFERENCE}", ref).replace("${VALUE}", valor)
            if _val(b, "show_name") == "yes":
                t = f"{nome}: {t}"
            ta = _um(b, "at")
            an = math.radians(float(ta[3]) if len(ta) > 3 else 0)
            r = orientar(*vira(math.cos(an), -math.sin(an)), *vira(-math.sin(an), -math.cos(an)), h, v)
            dono.append(texto(cor or ("ref" if nome in ("Reference", "Value") else "campo"), float(ta[1]), float(ta[2]), r[0], tam, r[1], r[2], t, forte))
        if _val(q, "dnp", "no") == "yes":
            c = _limites(dono)
            if c:
                dono += [linha("dnp", 0.3, [(c[0], c[1]), (c[2], c[3])]), linha("dnp", 0.3, [(c[0], c[3]), (c[2], c[1])])]

    def pino(self, g, m, vira, P, p, depois, afasta, sem_nome, sem_num, alt, forca, valor, i):
        at = _um(g, "at")
        x, y, ang, comp = float(at[1]), float(at[2]), math.radians(float(at[3]) if len(at) > 3 else 0), _num(g, "length", 2.54)
        nn, nu = _um(g, "name") or ["", "~"], _um(g, "number") or ["", ""]
        nome, num = alt.get(nu[1]) or nn[1], nu[1]
        a, b = m(x, y), m(x + comp * math.cos(ang), y + comp * math.sin(ang))
        no, u = P(*a), self.e.u
        esc = _sim(g, "hide")
        nums = re.sub(r"[\[\]]", "", num).split(",") if num.startswith("[") else [num]
        p["pinos"].append((*a, _faixas(nums), no, *b))
        if nome not in ("", "~"):
            p.setdefault("nomes", {}).update({k: _limpo(nome).replace("~{", "").replace("}", "") for k in _faixas(nums)})
        if g[1] == "no_connect":
            no = P(*a) + (nums[0], p["ref"])                # pino sem ligação interna nunca se junta, nem com outro no mesmo lugar
            p["pinos"][-1] = (*a, _faixas(nums), no, *b)
        elif forca and g[1] == "power_in":                # o PWR_FLAG é de saída: não dá nome à rede
            local = "local" in forca[1:]
            u.junta(no, ("local", i, _nome_rede(valor)))
            if not local:
                u.junta(no, ("global", _nome_rede(valor)))
            self.e.rotulo(no, _nome_rede(valor), 5)
        elif esc and g[1] == "power_in" and nome not in ("", "~"):
            u.junta(no, ("global", _nome_rede(nome)))
        if esc:
            return
        dx, dy = vira(math.cos(ang), -math.sin(ang))
        bola = 0.0
        if len(g) > 2 and "inverted" in str(g[2]):
            bola = 0.635
            p["prims"].append(circulo("corpo", FINA, b[0] - dx * bola, b[1] - dy * bola, bola))
        if len(g) > 2 and "clock" in str(g[2]):
            p["prims"].append(linha("corpo", FINA, [(b[0] - dy * .8, b[1] + dx * .8), (b[0] + dx * 1.3, b[1] + dy * 1.3), (b[0] + dy * .8, b[1] - dx * .8)]))
        if comp > 0.01:
            p["prims"].append(linha("pino", FINA, [a, (b[0] - dx * 2 * bola, b[1] - dy * 2 * bola)]))
        em_pe = abs(dy) > abs(dx)
        rot, sinal = (90, -1 if dy < 0 else 1) if em_pe else (0, -1 if dx > 0 else 1)
        mx, my = (a[0] + b[0]) / 2, (a[1] + b[1]) / 2
        lado = lambda d: (mx - d, my) if em_pe else (mx, my - d)
        tn, tu = _letra(nn), _letra(nu)
        tem_nome = nome not in ("", "~") and not sem_nome and tn[0] > .05
        if tem_nome and afasta > 0:
            depois.append(texto("nome_pino", b[0] + dx * afasta, b[1] + dy * afasta, rot, tn[0], sinal, 0, _limpo(nome)))
        elif tem_nome:
            depois.append(texto("nome_pino", *lado(.3), rot, tn[0], 0, 1, _limpo(nome)))
        if not sem_num and num and num != "~" and tu[0] > .05 and comp > .3:
            depois.append(texto("num_pino", *lado(-.3 if tem_nome and afasta <= 0 else .3), rot, tu[0], 0, -1 if tem_nome and afasta <= 0 else 1, num))

    def filha(self, f, i, q, P, no_fio, caminho, longo, curto, nome, acima):
        x, y = _pt(q, "at")
        w, h = _pt(q, "size")
        prop = {p[1].replace(" ", "").lower(): p for p in _todos(q, "property")}
        n, arq = prop.get("sheetname", ["", "", "?"])[2], prop.get("sheetfile", ["", "", ""])[2]
        esp, st = _traco(q)
        f.livres.append(linha(_cor(st, "folha"), max(esp, .2), [(x, y), (x + w, y), (x + w, y + h), (x, y + h)], True, _cor(_um(q, "fill") or [], "folha_miolo")))
        for k in ("sheetname", "sheetfile"):
            if k in prop and not _letra(prop[k])[5]:
                b, ta = prop[k], _um(prop[k], "at")
                tam, hh, v, forte, cor, _ = _letra(b)
                f.livres.append(texto(cor or ("folha_nome" if k == "sheetname" else "folha_arquivo"), float(ta[1]), float(ta[2]), 90 if round(float(ta[3]) / 90) % 2 else 0, tam, hh, v, b[2], forte))
        alvo = os.path.normpath(os.path.join(os.path.dirname(caminho), arq.replace("\\", "/")))
        if not os.path.isfile(alvo):
            alvo = os.path.normpath(os.path.join(self.pasta, arq.replace("\\", "/")))
        uid, k = _val(q, "uuid", ""), None
        if os.path.isfile(alvo) and alvo not in acima and len(self.e.folhas) < MAX_FOLHAS:
            k = len(self.e.folhas)
            f.filhas.append((k, (x, y, x + w, y + h)))
            try:
                self.folha(alvo, f"{longo}/{uid}", f"{curto}/{uid}", f"{nome} / {n}", acima)
            except ErroDeLeitura:
                if self.e.folhas[k:]:
                    raise
                f.filhas.pop()
                k = None
        for p in _todos(q, "pin"):
            a, at = _pt(p, "at"), _um(p, "at")
            no, t = P(*a), _nome_rede(p[1])
            for b in no_fio(*a):
                self.e.u.junta(no, P(*b))
            if k is not None:
                self.e.u.junta(no, ("hier", k, t))
            self.e.rotulo(no, t, 1)
            tam, *_ = _letra(p)
            f.fio(no, bandeira("folha_pino", *a, (round(float(at[3]) / 90) + 2) % 4, tam, "h:" + p[2], p[1]))


def _faixas(nums):
    """Pinos empilhados do KiCad 9 em diante: [1-3,5] são os pinos 1, 2, 3 e 5."""
    saida = []
    for n in nums:
        g = re.fullmatch(r"\s*([A-Za-z]*)(\d+)-\1(\d+)\s*", n)
        saida += [f"{g.group(1)}{k}" for k in range(int(g.group(2)), min(int(g.group(3)), int(g.group(2)) + 500) + 1)] if g and len(nums) >= 1 and int(g.group(2)) < int(g.group(3)) else [n.strip()]
    return saida


def _sobre(x, y, a, b):
    """O ponto está em cima do trecho?"""
    if not (min(a[0], b[0]) - .005 <= x <= max(a[0], b[0]) + .005 and min(a[1], b[1]) - .005 <= y <= max(a[1], b[1]) + .005):
        return False
    return abs((b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0])) <= .01 * (math.dist(a, b) or 1)


def _paragrafo(cor, x, y, rot, tam, h, v, t, forte=0):
    ls, passo, saida = t.split("\n"), tam * 1.62, []
    ini = {-1: 0, 0: -(len(ls) - 1) / 2, 1: -(len(ls) - 1)}[v] * passo
    for k, l in enumerate(ls):
        if l.strip():
            d = ini + k * passo
            saida.append(texto(cor, x + (d if rot else 0), y + (0 if rot else d), rot, tam, h, v, l, forte))
    return saida


def _imagem(q):
    import base64
    import io

    from PIL import Image
    d = "".join(x for x in (_um(q, "data") or [])[1:] if x.__class__ is str)
    try:
        im = Image.open(io.BytesIO(base64.b64decode(d)))
        if im.format not in ("PNG", "JPEG") or im.width * im.height > 40_000_000:
            return []
        ppi = im.info.get("dpi", (300, 300))[0] or 300
        k = 25.4 / (ppi if 20 < ppi < 5000 else 300) * _num(q, "scale", 1.0)
    except (OSError, ValueError):
        return []
    x, y = _pt(q, "at")
    w, h = im.width * k, im.height * k
    return [["i", round(x - w / 2, 3), round(y - h / 2, 3), round(w, 3), round(h, 3), f"data:image/{im.format.lower()};base64,{d}"]]


# ---------- qual arquivo ----------
def achar(placa):
    """Arquivo do esquema que acompanha a placa, ou None."""
    pasta, nome = os.path.split(placa)
    base, ext = os.path.splitext(nome)
    ext = ext.lower()
    if ext in (".kicad_pcb", ".kicad_pro"):
        a = os.path.join(pasta, base + ".kicad_sch")
        if os.path.isfile(a):
            return a
        todos = [q for q in glob.glob(os.path.join(glob.escape(pasta), "*.kicad_sch")) if not os.path.basename(q).startswith("_autosave")]
        return todos[0] if len(todos) == 1 else next((q for q in (os.path.join(pasta, base + ".sch"),) if os.path.isfile(q)), None)
    if ext == ".brd":
        a = os.path.join(pasta, base + ".sch")
        return a if os.path.isfile(a) else None
    if ext.endswith("pcbdoc"):
        for prj in glob.glob(os.path.join(glob.escape(pasta), "*.[Pp][Rr][Jj][Pp][Cc][Bb]")):
            from .esquema_outros import do_projeto
            pcb, sch = do_projeto(prj)
            if sch and nome.lower() in pcb:
                return prj
        todos = glob.glob(os.path.join(glob.escape(pasta), "*.[Ss][Cc][Hh][Dd][Oo][Cc]"))
        return todos[0] if len(todos) == 1 else None
    return None


def ler_esquema(caminho, placa=None) -> Esquema:
    nome = os.path.basename(caminho)
    from . import esquema_outros as outros
    try:
        ext = os.path.splitext(caminho)[1].lower()
        if ext == ".kicad_sch":
            return _KicadSch(os.path.abspath(caminho)).montar()
        if ext in (".prjpcb", ".schdoc"):
            return outros.ler_altium(caminho, placa)
        with open(caminho, "rb") as f:
            ini = f.read(4000)
        if ini.lstrip().startswith(b"EESchema"):
            raise ErroDeLeitura(T("O esquema {0} é do KiCad 5 ou anterior. Abra no KiCad atual e salve novamente.", nome))
        if b"<eagle" in ini:
            return outros.ler_eagle(caminho)
        raise ErroDeLeitura(T("{0} não é um esquema do KiCad, do Altium nem do Eagle.", nome))
    except (ErroDeLeitura, MemoryError):
        raise
    except OSError as e:
        raise ErroDeLeitura(T("Não foi possível abrir {0} ({1}).", nome, e.strerror or T("arquivo corrompido"))) from None
    except Exception:       # arquivo pela metade ou de versão desconhecida
        traceback.print_exc()
        raise ErroDeLeitura(T("Não foi possível ler o esquema {0}. Ele pode estar incompleto ou ser de uma versão desconhecida.", nome)) from None


__all__ = ["ler_esquema", "achar", "Esquema", "FILTRO"]
