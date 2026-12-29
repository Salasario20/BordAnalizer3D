"""Esquemas do Altium (.SchDoc) e do Eagle e do Fusion (.sch), no mesmo desenho do KiCad. Só leitura."""
from __future__ import annotations

import math
import os
import re
import xml.etree.ElementTree as ET

import olefile

from .altium import _f, _Fita, _props
from .eagle import _curva, _g, _rot
from .esquema import FINA, MAX_FOLHAS, Esquema, Folha, _paragrafo, _sobre, bandeira, circulo, linha, orientar, texto
from .idioma import T
from .ipc2581 import ErroDeLeitura

# ---------- Altium ----------
K = 0.254                       # a unidade do esquema é 10 mil
PAPEL = [(1150, 760), (1550, 1110), (2230, 1570), (3150, 2230), (4460, 3150), (950, 750), (1500, 950), (2000, 1500), (3200, 2000), (4200, 3200), (1100, 850), (1400, 850), (1700, 1100),
         (990, 790), (1540, 990), (2060, 1560), (3260, 2060), (4280, 3280)]
DIR = [(1, 0), (0, -1), (-1, 0), (0, 1)]           # orientação 0 a 3, com Y para baixo


def do_projeto(prj):
    """(placas, esquemas) do .PrjPcb: as placas só com o nome, em minúsculas; os esquemas com o caminho."""
    try:
        with open(prj, "rb") as f:
            t = f.read(8_000_000).decode("utf-8", "replace")
    except OSError:
        return [], []
    docs = [d.strip().replace("\\", os.sep) for d in re.findall(r"^DocumentPath=(.+?)\s*$", t, re.M)]
    pasta = os.path.dirname(prj)
    sch = [os.path.normpath(os.path.join(pasta, d)) for d in docs if d.lower().endswith(".schdoc")]
    return [os.path.basename(d).lower() for d in docs if d.lower().endswith("pcbdoc")], [s for s in dict.fromkeys(sch) if os.path.isfile(s)]


def _cor(p, k, padrao):
    v = int(_f(p.get(k), 0))
    return f"#{v & 255:02x}{v >> 8 & 255:02x}{v >> 16 & 255:02x}" if v else padrao


def ler_altium(caminho, placa=None) -> Esquema:
    if caminho.lower().endswith(".prjpcb"):
        arqs = do_projeto(caminho)[1]
        if not arqs:
            raise ErroDeLeitura(T("O projeto {0} não tem esquema, ou os arquivos dele não estão na pasta.", os.path.basename(caminho)))
    else:
        arqs = [caminho]
    e = Esquema([caminho] + [a for a in arqs if a != caminho])
    # um mesmo desenho pode valer para vários canais: cada caminho de folhas da placa vira uma folha
    da_placa = {}
    for ref, p in (placa.pecas.items() if placa else ()):
        cod, _, onde = p.origem.partition("|")
        if cod:
            pre, _, ult = cod.rpartition("\\")
            da_placa.setdefault(ult.upper(), []).append((pre, onde, ref))
    lidos = [(a, _registros(a)) for a in arqs]
    lidos.sort(key=lambda x: not any(r.get("RECORD") == "15" for r in x[1]))          # a folha que chama as outras vem primeiro
    for a, regs in lidos:
        ids = {r.get("UNIQUEID", "").upper() for r in regs if r.get("RECORD") == "1"}
        canais = {}
        for i in ids & set(da_placa):
            for pre, onde, ref in da_placa[i]:
                canais.setdefault((pre, onde), {})[i] = ref
        base = os.path.splitext(os.path.basename(a))[0]
        if len(canais) > 1:         # sobra de peça trocada à mão não é canal
            m = max(map(len, canais.values()))
            canais = {k: v for k, v in canais.items() if len(v) >= max(1, m * .25)}
        for (pre, onde), refs in sorted(canais.items(), key=lambda c: c[0][1]) or [(("", ""), {})]:
            if len(e.folhas) < MAX_FOLHAS:
                nome = onde.replace("\\", " / ") if onde and len(canais) > 1 else base
                _FolhaAltium(e, regs, nome, refs, len(e.folhas)).montar()
    # clicar no bloco de uma folha abre o desenho dela
    nomes, vezes = {}, {}
    for i, f in enumerate(e.folhas):
        nomes.setdefault(f.arquivo, i)
        vezes[f.arquivo] = vezes.get(f.arquivo, 0) + 1
    for f in e.folhas:
        for no, arq, n in f.entradas:
            if vezes.get(arq) == 1:         # com vários canais não dá para saber de qual é a entrada
                e.u.junta(no, ("porta", nomes[arq], n))
        f.filhas = [(nomes[arq], c) for arq, c in f.filhas if arq in nomes]
    return e


def _registros(caminho):
    nome = os.path.basename(caminho)
    if not olefile.isOleFile(caminho):
        raise ErroDeLeitura(T("O esquema {0} está no formato antigo de texto (ASCII). No Altium, use File > Save As e escolha o formato binário.", nome))
    with olefile.OleFileIO(caminho) as o:
        f, r = _Fita(o.openstream("FileHeader").read()), []
        while f.resta >= 4:
            n = f.ler("I")
            tipo, n = n >> 24, n & 0xFFFFFF
            if n > f.resta:
                raise ErroDeLeitura(T("O arquivo do Altium está truncado."))
            r.append(_props(f.b[f.i:f.i + n]) if tipo == 0 else {"RECORD": f"b{tipo}"})
            f.pula(n)
    for x in r:
        x["_arq"] = os.path.splitext(nome)[0].lower()
    return r[1:]


class _FolhaAltium:
    def __init__(self, e, regs, nome, refs, i):
        self.e, self.regs, self.nome, self.refs, self.i = e, regs, nome, refs, i
        s = next((r for r in regs if r.get("RECORD") == "31"), {})
        n = int(_f(s.get("SHEETSTYLE"), 0))
        w, h = (_f(s.get("CUSTOMX"), 1500), _f(s.get("CUSTOMY"), 950)) if s.get("USECUSTOMSHEET") == "T" else PAPEL[n] if n < len(PAPEL) else PAPEL[0]
        if s.get("WORKSPACEORIENTATION") == "1":
            w, h = h, w
        self.h, self.fontes = h, {k: (_f(s.get(f"SIZE{k}"), 10), s.get(f"BOLD{k}") == "T") for k in range(1, int(_f(s.get("FONTIDCOUNT"), 0)) + 1)}
        self.f = Folha(nome, [0, 0, w * K, h * K])
        self.f.arquivo, self.f.entradas = regs[0]["_arq"] if regs else "", []

    def xy(self, r, a="LOCATION.X", b="LOCATION.Y"):
        v = lambda k: _f(r.get(k)) + _f(r.get(k + "_FRAC")) / 100000
        return v(a) * K, (self.h - v(b)) * K

    def pontos(self, r):
        return [self.xy(r, f"X{k}", f"Y{k}") for k in range(1, int(_f(r.get("LOCATIONCOUNT"), 0)) + 1)]

    def letra(self, r):
        t, b = self.fontes.get(int(_f(r.get("FONTID"), 1)), (10, False))
        return t * K * .62, int(b)

    def no(self, x, y):
        return self.i, round(x * 100), round(y * 100)

    def montar(self):
        e, f, regs = self.e, self.f, self.regs
        e.folhas.append(f)
        w, h = f.caixa[2:]
        f.livres.append(linha("moldura", .15, [(2.5, 2.5), (w - 2.5, 2.5), (w - 2.5, h - 2.5), (2.5, h - 2.5)], True))
        param = {}
        for r in regs:
            if r.get("RECORD") in ("41", "34") and "NAME" in r:
                param.setdefault(r.get("OWNERINDEX"), {})[r["NAME"].lower()] = r.get("TEXT", "")
        desig = {k: next((r.get("TEXT", "") for r in regs if r.get("RECORD") == "34" and r.get("OWNERINDEX") == str(k)), "") for k, r in enumerate(regs) if r.get("RECORD") == "1"}
        # as outras partes de um CI dividido têm código próprio: valem pelo nome
        por_nome = {desig[k]: self.refs[r["UNIQUEID"].upper()] for k, r in enumerate(regs) if k in desig and r.get("UNIQUEID", "").upper() in self.refs}
        donos = {}
        for k, r in enumerate(regs):
            if r.get("RECORD") == "1":
                ref = self.refs.get(r.get("UNIQUEID", "").upper()) or por_nome.get(desig[k]) or desig[k]
                q = param.get(str(k), {})
                val = q.get("comment", "")
                p = f.peca(ref, q.get(val[1:].lower(), "") if val.startswith("=") else val or r.get("LIBREFERENCE", ""))
                donos[str(k)] = (p, r, q, {"textos": []})
        fios = [self.pontos(r) for r in regs if r.get("RECORD") == "27"]
        trechos = [(a, b) for p in fios for a, b in zip(p, p[1:])]
        for p in fios:
            for q in p[1:]:
                e.u.junta(self.no(*p[0]), self.no(*q))
        junta = lambda x, y: [e.u.junta(self.no(x, y), self.no(*a)) for a, b in trechos if _sobre(x, y, a, b)]
        for p in fios:
            if len(p) > 1:
                junta(*p[0])
                junta(*p[-1])
        for k, r in enumerate(regs):
            self.um(r, k, donos, param, junta)
        for p, _, _, x in donos.values():
            p["prims"].sort(key=lambda z: 0 if z[0] in "lc" and z[-1] else 1)
            p["prims"] += x["textos"]

    def um(self, r, k, donos, param, junta):
        t, f, e = r.get("RECORD"), self.f, self.e
        dono = donos.get(r.get("OWNERINDEX"))
        if dono:
            parte = int(_f(r.get("OWNERPARTID"), -1))
            if parte > 0 and parte != int(_f(dono[1].get("CURRENTPARTID"), 1)) or int(_f(r.get("OWNERPARTDISPLAYMODE"), 0)) != int(_f(dono[1].get("DISPLAYMODE"), 0)):
                return
        sai = dono[0]["prims"] if dono else f.livres
        letras = dono[3]["textos"] if dono else f.livres
        esp = [.1, .254, .76, 1.27][min(3, int(_f(r.get("LINEWIDTH"), 0)))]
        cor = _cor(r, "COLOR", "corpo" if dono else "nota")
        if cor == "#800000" and dono:
            cor = "corpo"
        cheio = _cor(r, "AREACOLOR", 0) if r.get("ISSOLID") == "T" and r.get("TRANSPARENT") != "T" else 0
        if cheio == "#ffffb0":
            cheio = "miolo"
        if t == "2":
            self.pino(r, dono, junta)
        elif t in ("6", "7", "5"):
            p = self.pontos(r)
            if t == "5" and len(p) == 4:
                p = [tuple((1 - u) ** 3 * p[0][i] + 3 * u * (1 - u) ** 2 * p[1][i] + 3 * u * u * (1 - u) * p[2][i] + u ** 3 * p[3][i] for i in (0, 1)) for u in (q / 16 for q in range(17))]
            if len(p) > 1:
                sai.append(linha(cor, esp, p, t == "7", cheio if t == "7" else 0))
        elif t == "13":
            sai.append(linha(cor, esp, [self.xy(r), self.xy(r, "CORNER.X", "CORNER.Y")]))
        elif t in ("10", "14", "28", "209"):
            a, b = self.xy(r), self.xy(r, "CORNER.X", "CORNER.Y")
            if t in ("10", "14") or r.get("SHOWBORDER") == "T" or cheio:
                sai.append(linha(cor, esp, [a, (b[0], a[1]), b, (a[0], b[1])], True, cheio))
            if t in ("28", "209") and r.get("TEXT"):
                tam, forte = self.letra(r)
                x0, y0 = min(a[0], b[0]), min(a[1], b[1])
                al = {"1": -1, "2": 0, "3": 1}.get(r.get("ALIGNMENT"), -1)
                letras += _paragrafo(_cor(r, "TEXTCOLOR", "nota"), {-1: x0 + 1, 0: (a[0] + b[0]) / 2, 1: max(a[0], b[0]) - 1}[al], y0 + tam, 0, tam, al, -1, r["TEXT"].replace("~1", "\n"), forte)
        elif t in ("8", "11", "12"):
            x, y = self.xy(r)
            a = (_f(r.get("RADIUS")) + _f(r.get("RADIUS_FRAC")) / 100000) * K
            b = (_f(r.get("SECONDARYRADIUS")) + _f(r.get("SECONDARYRADIUS_FRAC")) / 100000) * K if "SECONDARYRADIUS" in r or "SECONDARYRADIUS_FRAC" in r else a
            i, g = (0, 360) if t == "8" else (_f(r.get("STARTANGLE")), _f(r.get("ENDANGLE"), 360))
            v = (g - i) % 360 or 360
            if v == 360 and abs(a - b) < .01:
                sai.append(circulo(cor, esp, x, y, a, cheio if t == "8" else 0))
            else:
                n = max(4, int(v / 10))
                sai.append(linha(cor, esp, [(x + a * math.cos(math.radians(i + v * q / n)), y - b * math.sin(math.radians(i + v * q / n))) for q in range(n + 1)], v == 360, cheio if t == "8" else 0))
        elif t in ("4", "34", "41", "32", "33"):
            self.escrito(r, t, dono, param, letras)
        elif t == "27":
            p = self.pontos(r)
            if len(p) > 1:
                f.fio(self.no(*p[0]), linha(_cor(r, "COLOR", "fio"), .2, p))
        elif t == "26":
            p = self.pontos(r)
            if len(p) > 1:
                f.fio(None, linha(_cor(r, "COLOR", "barramento"), .5, p))
        elif t == "37":
            a, b = self.xy(r), self.xy(r, "CORNER.X", "CORNER.Y")
            e.u.junta(self.no(*a), self.no(*b))
            junta(*a)
            junta(*b)
            f.fio(self.no(*a), linha(_cor(r, "COLOR", "fio"), .2, [a, b]))
        elif t == "29":
            x, y = self.xy(r)
            junta(x, y)
            f.fio(self.no(x, y), circulo("fio", 0, x, y, .45, "fio"))
        elif t == "22":
            x, y = self.xy(r)
            f.livres += [linha("nc", .2, [(x - .8, y - .8), (x + .8, y + .8)]), linha("nc", .2, [(x - .8, y + .8), (x + .8, y - .8)])]
        elif t == "25":
            x, y = self.xy(r)
            n = r.get("TEXT", "")
            junta(x, y)
            self.batizar(x, y, ("local", self.i, _sem_barra(n)), n, 2)
            tam, forte = self.letra(r)
            o = int(_f(r.get("ORIENTATION"), 0)) % 4
            f.fio(self.no(x, y), texto("rotulo", x, y, 90 if o % 2 else 0, tam, 1 if o in (2, 3) else -1, 1, _barra(n), forte))
        elif t == "17":
            self.energia(r, junta)
        elif t == "18":
            self.porta(r, junta)
        elif t == "15":
            x, y = self.xy(r)
            w, h = _f(r.get("XSIZE")) * K, _f(r.get("YSIZE")) * K
            f.livres.append(linha(_cor(r, "COLOR", "folha"), .2, [(x, y), (x + w, y), (x + w, y + h), (x, y + h)], True, "folha_miolo"))
            arq = next((q.get("TEXT", "") for q in self.regs if q.get("RECORD") == "33" and q.get("OWNERINDEX") == str(k)), "")
            if arq:
                f.filhas.append((os.path.splitext(os.path.basename(arq.replace("\\", "/")))[0].lower(), (x, y, x + w, y + h)))
        elif t == "16":
            q = self.regs[int(_f(r.get("OWNERINDEX"), 0))]
            if q.get("RECORD") == "15":
                x, y = self.xy(q)
                w, h, d, lado = _f(q.get("XSIZE")) * K, _f(q.get("YSIZE")) * K, _f(r.get("DISTANCEFROMTOP")) * 10 * K, int(_f(r.get("SIDE"), 0))
                x, y = [(x, y + d), (x + w, y + d), (x + d, y), (x + d, y + h)][lado]
                junta(x, y)
                self.batizar(x, y, None, r.get("NAME", ""), 1)
                arq = next((v.get("TEXT", "") for v in self.regs if v.get("RECORD") == "33" and v.get("OWNERINDEX") == r.get("OWNERINDEX")), "")
                f.entradas.append((self.no(x, y), os.path.splitext(os.path.basename(arq.replace("\\", "/")))[0].lower(), _sem_barra(r.get("NAME", ""))))
                f.fio(self.no(x, y), bandeira("folha_pino", x, y, [0, 2, 3, 1][lado], self.letra(r)[0], "h:input", _barra(r.get("NAME", ""))))

    def batizar(self, x, y, grupo, n, forca):
        no = self.no(x, y)
        if grupo and n:
            self.e.u.junta(no, grupo)
        self.e.rotulo(no, _sem_barra(n), forca)

    def pino(self, r, dono, junta):
        if not dono:
            return
        x, y = self.xy(r)
        g = int(_f(r.get("PINCONGLOMERATE"), 0))
        dx, dy = DIR[g & 3]
        c = (_f(r.get("PINLENGTH")) + _f(r.get("PINLENGTH_FRAC")) / 100000) * K
        a, b = (x + dx * c, y + dy * c), (x, y)              # a: ponta que recebe o fio; b: encosta no corpo
        n = r.get("DESIGNATOR", "")
        junta(*a)
        dono[0]["pinos"].append((*a, [n], self.no(*a), *b))
        if r.get("NAME") and n:
            dono[0].setdefault("nomes", {})[n] = _sem_barra(r["NAME"])
        if g & 4:
            return
        dono[0]["prims"].append(linha("pino", FINA, [a, b]))
        if r.get("SYMBOL_OUTEREDGE") == "1":
            dono[0]["prims"].append(circulo("corpo", FINA, x + dx * .6, y + dy * .6, .6, "papel"))
        rot, h = (90, 1 if dy < 0 else -1) if dy else (0, 1 if dx > 0 else -1)
        if g & 8 and r.get("NAME"):
            dono[3]["textos"].append(texto("nome_pino", x - dx * 1.2, y - dy * 1.2, rot, 1.55, h, 0, _barra(r["NAME"])))
        if g & 16 and n:
            dono[3]["textos"].append(texto("num_pino", *((x + dx * c / 2 - .3, y + dy * c / 2) if dy else (x + dx * c / 2, y - .3)), rot, 1.4, 0, 1, n))

    def escrito(self, r, t, dono, param, letras):
        s = r.get("TEXT", "")
        if r.get("ISHIDDEN") == "T" or not s or s == "*" or "LOCATION.X" not in r and t == "41":
            return
        if s.startswith("="):
            q = param.get(r.get("OWNERINDEX"), {})
            s = q.get(s[1:].strip().lower(), "")
            if not s or s == "*":
                return
        cor = "ref" if t == "34" else "folha_nome" if t in ("32", "33") else "campo" if dono else _cor(r, "COLOR", "nota")
        if t == "34" and dono:
            s = dono[0]["ref"]
            if int(_f(dono[1].get("PARTCOUNT"), 2)) > 2:
                s += chr(64 + max(1, int(_f(dono[1].get("CURRENTPARTID"), 1))))
        tam, forte = self.letra(r)
        o, j = int(_f(r.get("ORIENTATION"), 0)) % 4, int(_f(r.get("JUSTIFICATION"), 0)) % 9
        a = math.radians(90 * o)
        rot, h, v = orientar(math.cos(a), -math.sin(a), -math.sin(a), -math.cos(a), j % 3 - 1, 1 - j // 3)
        letras += _paragrafo(cor, *self.xy(r), rot, tam, h, v, s.replace("~1", "\n"), forte)

    def energia(self, r, junta):
        x, y = self.xy(r)
        n = r.get("TEXT", "")
        junta(x, y)
        self.batizar(x, y, ("global", _sem_barra(n)), n, 5)
        dx, dy = DIR[int(_f(r.get("ORIENTATION"), 0)) % 4]
        st, d = int(_f(r.get("STYLE"), 0)), 2.54
        P = lambda u, v: (x + dx * u - dy * v, y + dy * u + dx * v)
        ps = [linha("fio_energia", .2, [(x, y), P(d, 0)])]
        if st == 0:
            ps = [linha("fio_energia", .2, [(x, y), P(1.3, 0)]), circulo("fio_energia", .2, *P(1.9, 0), .6)]
        elif st == 1:
            ps.append(linha("fio_energia", .2, [P(d - 1, -.8), P(d, 0), P(d - 1, .8)]))
        elif st == 3:
            ps.append(linha("fio_energia", .2, [P(d + .5 * math.sin(q * math.pi / 4), -1.2 + q * .3) for q in range(9)]))
        elif st in (4, 6):
            ps += [linha("fio_energia", .2, [P(d + q * .6, -1.5 + q * .5), P(d + q * .6, 1.5 - q * .5)]) for q in range(3)]
        elif st == 5:
            ps.append(linha("fio_energia", .2, [P(d, -1.5), P(d, 1.5), P(d + 1.6, 0)], True))
        else:
            ps.append(linha("fio_energia", .2, [P(d, -1.3), P(d, 1.3)]))
        if r.get("SHOWNETNAME", "T") != "F" and n:
            u = d + (2 if st in (4, 5, 6) else .8)
            ps.append(texto("ref", *P(u, 0), 90 if dy else 0, self.letra(r)[0], (1 if dy > 0 else -1) if dy else (-1 if dx > 0 else 1), 0, _barra(n)))
        self.f.fio(self.no(x, y), *ps)

    def porta(self, r, junta):
        x, y = self.xy(r)
        n, w, h = r.get("NAME", ""), _f(r.get("WIDTH"), 50) * K, _f(r.get("HEIGHT"), 10) * K / 2
        em_pe = int(_f(r.get("STYLE"), 0)) > 3
        p = (x, y - w) if em_pe else (x + w, y)
        for a in ((x, y), p):
            junta(*a)
        self.e.u.junta(self.no(x, y), self.no(*p))
        self.batizar(x, y, ("porta", self.i, _sem_barra(n)), n, 3)
        q = [(x, y - h), (x + w - h, y - h), (x + w, y), (x + w - h, y + h), (x, y + h)]
        if em_pe:
            q = [(x - h, y), (x - h, y - w + h), (x, y - w), (x + h, y - w + h), (x + h, y)]
        c = ((x + p[0]) / 2, (y + p[1]) / 2)
        self.f.fio(self.no(x, y), linha("global", .15, q, True, "porta"), texto("global", *c, 90 if em_pe else 0, self.letra(r)[0], 0, 0, _barra(n)))


def _barra(t):
    r"""R\E\S\E\T\ no Altium é o nome com barra em cima."""
    if "\\" not in t:
        return t
    return re.sub(r"(?:[^\\]\\)+", lambda m: "~{" + m.group(0).replace("\\", "") + "}", t)


def _sem_barra(t):
    return t.replace("\\", "")


# ---------- Eagle e Fusion ----------
CAMADA = {94: "corpo", 95: "ref", 96: "ref", 91: "fio", 92: "barramento", 97: "nota", 90: "folha"}
ALINHA = {"bottom": 1, "center": 0, "top": -1}


def ler_eagle(caminho) -> Esquema:
    nome = os.path.basename(caminho)
    with open(caminho, "rb") as f:
        b = f.read()
    if b"<!ENTITY" in b[:20000]:
        raise ErroDeLeitura(T("{0} tem um cabeçalho recusado por segurança. Salve novamente no Eagle.", nome))
    try:
        r = ET.fromstring(b).find("drawing/schematic")
    except ET.ParseError:
        r = None
    if r is None:
        raise ErroDeLeitura(T("{0} não é um esquema do Eagle, ou está incompleto.", nome))
    e = Esquema([caminho])
    g = _EagleSch(e, r)
    g.folhas(r, "", os.path.splitext(nome)[0])
    # projeto em módulos: cada uso do módulo tem as folhas dele, com o prefixo no nome das peças
    usos = [(i.get("name"), i.get("module")) for i in r.iter("moduleinst")]
    mods = {m.get("name"): m for m in r.findall("modules/module")}
    for inst, m in dict.fromkeys(usos):
        if m in mods and len(e.folhas) < MAX_FOLHAS:
            g.folhas(mods[m], inst + ":", inst)
    return e


class _EagleSch:
    def __init__(self, e, r):
        self.e, self.r = e, r
        ch = lambda l: (l.get("name"), l.get("urn") or "")
        self.libs = {}
        for l in r.findall("libraries/library"):
            d = dict(sim={s.get("name"): s for s in l.findall("symbols/symbol")}, dev={s.get("name"): s for s in l.findall("devicesets/deviceset")})
            self.libs[ch(l)] = d
            self.libs.setdefault((l.get("name"), None), d)

    def folhas(self, r, pre, nome):
        partes = {p.get("name"): p for p in r.findall("parts/part")}
        fs = r.findall("sheets/sheet")
        for k, s in enumerate(fs):
            if len(self.e.folhas) >= MAX_FOLHAS:
                return
            f = Folha(nome if len(fs) == 1 else f"{nome} {k + 1}")
            self.e.folhas.append(f)
            for g in s.findall("plain/*"):
                f.livres += self.desenho(g, lambda x, y: (x, -y), (1, 0, 0, 1), {}, "nota")
            pontas = {}
            for i in s.findall("instances/instance"):
                self.instancia(f, i, partes, pre, pontas)
            for n in s.findall("nets/net"):
                no = ("rede", pre + n.get("name", ""))
                self.e.rotulo(no, pre + n.get("name", ""), 3)
                for q in n.iter():
                    if q.tag == "wire":
                        f.fio(no, linha("fio", _g(q, "width", FINA), [(x, -y) for x, y in _curva((_g(q, "x1"), _g(q, "y1")), (_g(q, "x2"), _g(q, "y2")), _g(q, "curve"))]))
                    elif q.tag == "junction":
                        f.fio(no, circulo("fio", 0, _g(q, "x"), -_g(q, "y"), .45, "fio"))
                    elif q.tag == "label":
                        a, esp = _rot(q)
                        an = math.radians(a)
                        c, st = (-math.cos(an) if esp else math.cos(an)), math.sin(an)
                        if q.get("xref") == "yes":
                            f.fio(no, bandeira("global", _g(q, "x"), -_g(q, "y"), (2 - round(a / 90)) % 4 if esp else round(a / 90) % 4, _g(q, "size", 1.778) * .72, "g:bidirectional", _exclama(n.get("name", ""))))
                        else:
                            rot, h, v = orientar(c, -st, -st, -math.cos(an), -1, 1)
                            f.fio(no, texto("rotulo", _g(q, "x"), -_g(q, "y"), rot, _g(q, "size", 1.778) * .72, h, v, _exclama(n.get("name", ""))))
                    elif q.tag == "pinref":
                        for p in pontas.get((q.get("part"), q.get("gate"), q.get("pin")), ()):
                            p[0]["pinos"][p[1]] = (*p[0]["pinos"][p[1]][:3], no, *p[0]["pinos"][p[1]][4:])
            for b in s.findall("busses/bus"):
                for q in b.iter("wire"):
                    f.fio(None, linha("barramento", max(_g(q, "width"), .5), [(_g(q, "x1"), -_g(q, "y1")), (_g(q, "x2"), -_g(q, "y2"))]))

    def instancia(self, f, i, partes, pre, pontas):
        p = partes.get(i.get("part"))
        if p is None:
            return
        lib = self.libs.get((p.get("library"), p.get("library_urn") or "")) or self.libs.get((p.get("library"), None)) or dict(sim={}, dev={})
        ds = lib["dev"].get(p.get("deviceset"))
        if ds is None:
            return
        gate = next((g for g in ds.findall("gates/gate") if g.get("name") == i.get("gate")), None)
        sim = lib["sim"].get(gate.get("symbol")) if gate is not None else None
        if sim is None:
            return
        dev = next((d for d in ds.findall("devices/device") if d.get("name", "") == p.get("device", "")), None)
        pads = {(c.get("gate"), c.get("pin")): c.get("pad", "").split() for c in dev.findall("connects/connect")} if dev is not None else {}
        tem_corpo = dev is not None and dev.get("package")
        valor = p.get("value") or (p.get("deviceset", "") + p.get("device", "") if ds.get("uservalue") != "yes" else "")
        valor = valor.replace("*", p.get("technology", ""))
        q = f.peca(pre + p.get("name", "") if tem_corpo else "", valor)
        a, esp = _rot(i)
        c, s = math.cos(math.radians(a)), math.sin(math.radians(a))
        k = -1 if esp else 1
        x0, y0 = _g(i, "x"), _g(i, "y")
        m = lambda x, y: (x0 + k * x * c - y * s, -(y0 + k * x * s + y * c))
        M = (k * c, -s, k * s, c)
        solto = i.get("smashed") == "yes"
        multi = len(ds.findall("gates/gate")) > 1
        troca = {">NAME": pre + p.get("name", "") + (i.get("gate", "") if multi and len(i.get("gate", "")) < 3 and "$" not in i.get("gate", "") else ""), ">VALUE": valor, ">PART": p.get("name", ""), ">GATE": i.get("gate", "")}
        letras = []
        for g in sim:
            if g.tag == "pin":
                self.pino(g, m, M, q, letras, pads.get((i.get("gate"), g.get("name")), []))
                pontas.setdefault((i.get("part"), i.get("gate"), g.get("name")), []).append((q, len(q["pinos"]) - 1))
            elif g.tag == "text":
                if not (solto and (g.text or "").strip().upper() in (">NAME", ">VALUE", ">PART", ">GATE")):
                    letras += self.desenho(g, m, M, troca, "corpo")
            else:
                q["prims"] += self.desenho(g, m, M, troca, "corpo")
        if solto:
            for t in i.findall("attribute"):
                nome = ">" + t.get("name", "")
                if nome in troca and t.get("display") != "off":
                    letras += self.escrito(t, troca[nome], lambda x, y: (x, -y), (1, 0, 0, 1), "ref")
        q["prims"].sort(key=lambda z: 0 if z[0] in "lc" and z[-1] else 1)
        q["prims"] += letras

    def pino(self, g, m, M, q, letras, pads):
        ang = math.radians(_rot(g)[0])
        x, y, c = _g(g, "x"), _g(g, "y"), {"point": 0, "short": 2.54, "middle": 5.08}.get(g.get("length"), 7.62)
        a, b = m(x, y), m(x + c * math.cos(ang), y + c * math.sin(ang))
        q["pinos"].append((*a, pads or [g.get("name", "")], None, *b))
        for k in pads:
            q.setdefault("nomes", {})[k] = g.get("name", "").split("@")[0].replace("!", "")
        dx, dy = M[0] * math.cos(ang) + M[1] * math.sin(ang), -(M[2] * math.cos(ang) + M[3] * math.sin(ang))
        fun = g.get("function", "")
        bola = .7 if "dot" in fun and c else 0
        if c:
            q["prims"].append(linha("pino", FINA, [a, (b[0] - dx * 2 * bola, b[1] - dy * 2 * bola)]))
        if bola:
            q["prims"].append(circulo("corpo", FINA, b[0] - dx * bola, b[1] - dy * bola, bola))
        if "clk" in fun:
            q["prims"].append(linha("corpo", FINA, [(b[0] - dy * .9, b[1] + dx * .9), (b[0] + dx * 1.6, b[1] + dy * 1.6), (b[0] + dy * .9, b[1] - dx * .9)]))
        em_pe = abs(dy) > abs(dx)
        rot, h = (90, -1 if dy < 0 else 1) if em_pe else (0, -1 if dx > 0 else 1)
        v = g.get("visible", "both")
        if v in ("both", "pin"):
            letras.append(texto("nome_pino", b[0] + dx * 1.6, b[1] + dy * 1.6, rot, 1.3, h, 0, _exclama(g.get("name", "").split("@")[0])))
        if v in ("both", "pad") and pads and c:
            mx, my = (a[0] + b[0]) / 2, (a[1] + b[1]) / 2
            letras.append(texto("num_pino", mx - (.3 if em_pe else 0), my - (0 if em_pe else .3), rot, 1.15, 0, 1, pads[0] + ("…" if len(pads) > 1 else "")))

    def escrito(self, g, t, m, M, cor):
        a, esp = _rot(g)
        an = math.radians(a)
        k = -1 if esp else 1
        vira = lambda x, y: (M[0] * x + M[1] * y, -(M[2] * x + M[3] * y))
        al = (g.get("align") or "bottom-left").split("-")
        v = ALINHA.get(al[0], 0)
        h = -1 if "left" in al else 1 if "right" in al else 0
        rot, h, v = orientar(*vira(k * math.cos(an), k * math.sin(an) if not esp else -math.sin(an)), *vira(-math.sin(an), math.cos(an)), h, v)
        return _paragrafo(cor, *m(_g(g, "x"), _g(g, "y")), rot, _g(g, "size", 1.778) * .72, h, v, t)

    def desenho(self, g, m, M, troca, padrao):
        cam = int(_g(g, "layer", 94))
        if cam in (93, 98, 99):
            return []
        cor = CAMADA.get(cam, padrao)
        if g.tag == "wire":
            p = _curva((_g(g, "x1"), _g(g, "y1")), (_g(g, "x2"), _g(g, "y2")), _g(g, "curve"))
            return [linha(cor, _g(g, "width", FINA) or FINA, [m(*q) for q in p])]
        if g.tag == "circle":
            w = _g(g, "width")
            return [circulo(cor, w or FINA, *m(_g(g, "x"), _g(g, "y")), _g(g, "radius"), 0 if w else cor)]
        if g.tag == "rectangle":
            x1, y1, x2, y2 = (_g(g, k) for k in ("x1", "y1", "x2", "y2"))
            a, cx, cy = math.radians(_rot(g)[0]), (x1 + x2) / 2, (y1 + y2) / 2
            gira = lambda x, y: (cx + (x - cx) * math.cos(a) - (y - cy) * math.sin(a), cy + (x - cx) * math.sin(a) + (y - cy) * math.cos(a))
            return [linha(cor, .01, [m(*gira(*q)) for q in ((x1, y1), (x2, y1), (x2, y2), (x1, y2))], True, cor)]
        if g.tag == "polygon":
            v = [(_g(q, "x"), _g(q, "y")) for q in g.findall("vertex")]
            return [linha(cor, _g(g, "width", FINA) or FINA, [m(*q) for q in v], True, cor)] if len(v) > 2 else []
        if g.tag == "text":
            t = (g.text or "").strip("\n")
            if t.strip().startswith(">"):
                t = troca.get(t.strip().upper(), "")
            return self.escrito(g, t, m, M, cor) if t.strip() else []
        if g.tag == "frame":
            x1, y1, x2, y2 = (_g(g, k) for k in ("x1", "y1", "x2", "y2"))
            return [linha(cor, .2, [m(*q) for q in ((x1 + d, y1 + d), (x2 - d, y1 + d), (x2 - d, y2 - d), (x1 + d, y2 - d))], True) for d in (0, 3.81)]
        return []


def _exclama(t):
    """No Eagle, !RESET é o nome com barra em cima; a barra termina no próximo ! ou no fim."""
    return re.sub(r"!([^!]+)!?", r"~{\1}", t) if "!" in t else t
