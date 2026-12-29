"""Lê ODB++ (.tgz, .tar, .zip ou pasta), exportado por Altium, Allegro, OrCAD, PADS, Xpedition e outros.

É uma árvore de pastas com texto: matrix (camadas), steps/<placa>/layers/<camada>/features (desenho),
eda/data (redes) e comp_+_top / comp_+_bot (peças). Tudo é lido na memória, sem extrair nada para o disco.
"""
from __future__ import annotations

import gzip
import io
import math
import os
import re
import tarfile
import zipfile

from shapely import STRtree
from shapely.geometry import LineString, Polygon
from shapely.ops import unary_union

from .idioma import T, numero
from .ipc2581 import ErroDeLeitura, _arco, _circulo, _ret_redondo
from .modelo import Camada, Furo, Malha, Pad, Peca, Placa, Trilha

MAIOR = 1500 * 1024 * 1024
QUER = re.compile(r"(^|/)(matrix/matrix|misc/info|steps/[^/]+/(stephdr|profile|attrlist|eda/data|layers/[^/]+/(features|components|attrlist|tools))|symbols/[^/]+/features)(\.z|\.gz)?$", re.I)
CORPO_VALOR = ("value", "val", "comp_value", "valor", "component_value", "comment")
CORPO_CODIGO = ("manufacturer part number", "manufacturer_part_number", "mfr_part_number", "mpn", "mfg_part_num", "manufacturer pn", "part_no", "part_number", "partnumber")


def _descomprime_z(b):
    """Formato .Z antigo do Unix (LZW), comum em ODB++."""
    if b[:2] == b"\x1f\x8b":
        return gzip.decompress(b)
    if b[:2] != b"\x1f\x9d":
        return b
    maxb, bloco = b[2] & 0x1F, bool(b[2] & 0x80)
    n, pos, base, tam = 9, 0, 3, len(b)
    tab = [bytes([i]) for i in range(256)] + ([b""] if bloco else [])
    saida, ant, total = [], None, 0
    while True:
        i = base + (pos >> 3)
        if i * 8 + (pos & 7) + n > tam * 8:
            break
        c = int.from_bytes(b[i:i + 4], "little") >> (pos & 7) & ((1 << n) - 1)
        pos += n
        if bloco and c == 256:
            # ao limpar a tabela, o leitor pula para o próximo grupo de 8 códigos
            resto = pos % (n * 8)
            pos += n * 8 - resto if resto else 0
            base += pos >> 3
            pos, n, ant = 0, 9, None
            tab = tab[:257]
            continue
        if ant is None:
            e = tab[c]
        else:
            if c > len(tab):
                raise ErroDeLeitura(T("Há um arquivo compactado corrompido dentro do ODB++."))
            e = tab[c] if c < len(tab) else ant + ant[:1]
            if len(tab) < 1 << maxb:
                tab.append(ant + e[:1])
        saida.append(e)
        total += len(e)
        if total > MAIOR:
            raise ErroDeLeitura(T("Este ODB++ excede o tamanho suportado."))
        ant = e
        if len(tab) >= 1 << n and n < maxb:
            resto = pos % (n * 8)
            pos += n * 8 - resto if resto else 0
            base += pos >> 3
            pos = 0
            n += 1
    return b"".join(saida)


def _arquivos(caminho):
    """{caminho em minúsculas: conteúdo}, só do que interessa."""
    saida, soma = {}, 0

    def poe(nome, tam, abre):
        nonlocal soma
        n = nome.replace("\\", "/").lower()
        if QUER.search(n):
            soma += tam
            if soma > MAIOR:
                raise ErroDeLeitura(T("Este ODB++ excede o tamanho suportado."))
            d = abre()
            if n.endswith((".z", ".gz")):
                d, n = _descomprime_z(d), n.rsplit(".", 1)[0]
            saida[n] = d
    if os.path.isdir(caminho):
        for p, _, fs in os.walk(caminho):
            for f in fs:
                c = os.path.join(p, f)
                poe(os.path.relpath(c, caminho), os.path.getsize(c), lambda c=c: open(c, "rb").read())
    elif zipfile.is_zipfile(caminho):
        with zipfile.ZipFile(caminho) as z:
            nomes = z.infolist()
            dentro = [i for i in nomes if re.search(r"\.(tgz|tar\.gz|tar)$", i.filename, re.I)]
            if dentro and not any(QUER.search(i.filename.replace("\\", "/")) for i in nomes):
                if dentro[0].file_size > MAIOR:
                    raise ErroDeLeitura(T("Este ODB++ excede o tamanho suportado."))
                with tarfile.open(fileobj=io.BytesIO(z.read(dentro[0]))) as t:
                    for m in t:
                        if m.isfile():
                            poe(m.name, m.size, lambda m=m: t.extractfile(m).read())
            for i in nomes:
                if not i.is_dir():
                    poe(i.filename, i.file_size, lambda i=i: z.read(i))
    else:
        with tarfile.open(caminho) as t:
            for m in t:
                if m.isfile():
                    poe(m.name, m.size, lambda m=m: t.extractfile(m).read())
    return saida


def eh_odb(caminho):
    """Confere pelo conteúdo se um .zip, .tgz ou pasta é ODB++."""
    try:
        if os.path.isdir(caminho):
            return any(os.path.isfile(os.path.join(p, "matrix", n)) for p in (caminho, *(e.path for e in os.scandir(caminho) if e.is_dir())) for n in ("matrix", "matrix.Z", "matrix.gz"))
        if zipfile.is_zipfile(caminho):
            with zipfile.ZipFile(caminho) as z:
                return any(re.search(r"(^|/)matrix/matrix(\.z)?$|\.(tgz|tar\.gz|tar)$", n.replace("\\", "/"), re.I) for n in z.namelist())
        return tarfile.is_tarfile(caminho)
    except (OSError, tarfile.TarError, EOFError):
        return False


def ler_odb(caminho) -> Placa:
    nome = os.path.basename(os.path.normpath(caminho))
    try:
        arqs = _arquivos(caminho)
        raiz = next((k[:-len("matrix/matrix")] for k in sorted(arqs, key=len) if k.endswith("matrix/matrix")), None)
        if raiz is None:
            raise ErroDeLeitura(T("{0} não é um ODB++: falta a pasta matrix. Se for um pacote de Gerber, exporte em ODB++ ou IPC-2581, porque o Gerber não informa componentes nem redes.", nome))
        return _Odb({k[len(raiz):]: v.decode("utf-8", "replace") for k, v in arqs.items() if k.startswith(raiz)}, caminho).montar()
    except ErroDeLeitura:
        raise
    except (OSError, tarfile.TarError, zipfile.BadZipFile, EOFError) as e:
        raise ErroDeLeitura(T("Não foi possível abrir {0} (arquivo corrompido ou incompleto).", nome)) from e
    except (ValueError, IndexError, KeyError, TypeError, AttributeError) as e:
        import traceback
        traceback.print_exc()
        raise ErroDeLeitura(T("{0} está incompleto ou em uma versão de ODB++ não suportada.", nome)) from e


def _estrutura(t):
    """Blocos NOME { CHAVE=valor }."""
    return [(m.group(1), {k.strip().upper(): v.strip() for k, s, v in (l.partition("=") for l in m.group(2).splitlines()) if s}) for m in re.finditer(r"^\s*([\w-]+)\s*\{(.*?)\}", t, re.S | re.M)]


def _attrs(t):
    return {k.strip().lower(): v.strip() for k, s, v in (l.partition("=") for l in t.splitlines()) if s}


def _escala(t, padrao):
    """mm por unidade de coordenada."""
    m = re.search(r"^\s*(?:UNITS\s*=|U)\s*(INCH|MM)\b", t[:4000], re.M | re.I)
    return (1.0 if m.group(1).upper() == "MM" else 25.4) if m else padrao


class _Odb:
    def __init__(self, a, caminho):
        self.a, self.caminho, self.avisos = a, caminho, []
        self.padrao = _escala(a.get("misc/info", ""), 25.4)
        self.usuario = {}

    # ---------- símbolos ----------
    def simbolo(self, nome, u):
        """Contornos de um símbolo, centrado no zero, em mm. u = mm por milésimo (mil ou micrômetro)."""
        n = nome.lower()
        num = [float(x) * u for x in re.findall(r"\d*\.?\d+", re.sub(r"^[a-z_]+", "", n))]
        if re.fullmatch(r"r[\d.]+", n):
            return [_circulo(num[0], 20)] if num[0] > 0 else []
        if re.fullmatch(r"s[\d.]+", n):
            return [_ret_redondo(num[0], num[0], 0)]
        m = re.fullmatch(r"rect([\d.]+)x([\d.]+)(?:x([rc])([\d.]+)(?:x(\d+))?)?", n)
        if m:
            w, h = float(m[1]) * u, float(m[2]) * u
            return [_ret_redondo(w, h, float(m[4]) * u if m[4] and not m[5] else 0)]
        if re.fullmatch(r"oval[\d.]+x[\d.]+", n):
            return [_ret_redondo(num[0], num[1], min(num[:2]) / 2, 6)]
        if re.fullmatch(r"di[\d.]+x[\d.]+", n):
            a, b = num[0] / 2, num[1] / 2
            return [[(a, 0), (0, b), (-a, 0), (0, -b)]]
        if re.fullmatch(r"oct[\d.]+x[\d.]+x[\d.]+", n):
            a, b, r = num[0] / 2, num[1] / 2, num[2]
            return [[(a - r, -b), (a, r - b), (a, b - r), (a - r, b), (r - a, b), (-a, b - r), (-a, r - b), (r - a, -b)]]
        if re.fullmatch(r"el[\d.]+x[\d.]+", n):
            return [[(x * num[0], y * num[1]) for x, y in _circulo(1, 24)]]
        if re.match(r"(donut_|thr|ths|tho|sr_|rc_)", n) and num:
            quad = n.startswith("donut_s") or n.startswith("donut_rc") or n.startswith("rc_") or n.startswith("ths")
            return [_ret_redondo(num[0], num[0], 0) if quad else _circulo(num[0], 24)]
        if re.fullmatch(r"(hex_l|hex_s|tri|bfr|bfs|moire|hole)[\d.x_a-z]*", n) and num:
            return [_circulo(num[0], 20)]
        if n not in self.usuario:
            self.usuario[n] = []                      # evita volta infinita se um símbolo citar a si mesmo
            t = self.a.get(f"symbols/{n}/features")
            if t:
                f = [q for q in self.desenho(t)[0] if q[2]]
                formas = [Polygon(p).buffer(0) for q in f if q[0] in "PS" for p in q[3]] + [LineString(q[3]).buffer(max(q[4] / 2, .005)) for q in f if q[0] in "LA"]
                formas = [q for q in formas if not q.is_empty]
                if formas:
                    g = unary_union(formas)
                    self.usuario[n] = [list(q.exterior.coords)[:-1] for q in getattr(g, "geoms", [g]) if q.geom_type == "Polygon"]
        return self.usuario[n]

    def desenho(self, t):
        """([tipo, índice, positivo, pontos ou contornos, largura, atributos, furos, (x, y)], nomes de atributo). Um item por linha de desenho."""
        k = _escala(t, self.padrao)
        su = 0.0254 if k == 25.4 else 0.001
        sims, nomes, feitos, i = {}, {}, [], 0
        linhas = iter(t.splitlines())
        for l in linhas:
            if not l or l[0] == "#":
                continue
            c = l[0]
            if c == "$":
                p = l[1:].split()
                sims[p[0]] = (p[1], {"I": .0254, "M": .001}.get(p[2] if len(p) > 2 else "", su))
                continue
            if c == "@":
                p = l[1:].split()
                nomes[p[0]] = p[1].lower() if len(p) > 1 else ""
                continue
            if c not in "LPASTB" or len(l) < 2 or l[1] != " ":
                continue
            corpo, _, at = l.partition(";")
            p = corpo.split()
            attr = dict(x.split("=", 1) if "=" in x else (x, "1") for x in at.split(";")[0].split(",") if x)
            item = [c, i, True, [], 0.0, attr, [], None]
            i += 1
            if c == "L":
                s, u = sims.get(p[5], ("r0", su))
                item[2] = p[6] == "P"
                item[3] = [(float(p[1]) * k, float(p[2]) * k), (float(p[3]) * k, float(p[4]) * k)]
                item[4] = self.largura(s, u)
            elif c == "A":
                s, u = sims.get(p[7], ("r0", su))
                item[2] = p[8] == "P"
                a, b = (float(p[1]) * k, float(p[2]) * k), (float(p[3]) * k, float(p[4]) * k)
                item[3] = [a] + _arco(*a, *b, float(p[5]) * k, float(p[6]) * k, p[10] == "Y" if len(p) > 10 else False)
                item[4] = self.largura(s, u)
            elif c == "P":
                x, y = float(p[1]) * k, float(p[2]) * k
                j, fator = 3, 1.0
                if p[3] == "-1":
                    j, fator = 5, float(p[5]) if len(p) > 8 else 1.0
                    s, u = sims.get(p[4], ("r0", su))
                    j = 5
                else:
                    s, u = sims.get(p[3], ("r0", su))
                item[2] = p[j + 1] == "P"
                o = int(p[j + 3]) if len(p) > j + 3 else 0
                ang, esp = (o % 4 * 90.0, o >= 4) if o < 8 else (float(p[j + 4]), o == 9)
                item[3] = [_por(q, x, y, ang, esp, fator) for q in self.simbolo(s, u)]
                item[7] = (x, y)
                item[4] = self.largura(s, u)
            elif c == "S":
                item[2] = p[1] == "P"
                pts, buraco = [], False
                for q in linhas:
                    r = q.split()
                    if not r:
                        continue
                    if r[0] == "OB":
                        pts, buraco = [(float(r[1]) * k, float(r[2]) * k)], len(r) > 3 and r[3] == "H"
                    elif r[0] == "OS":
                        pts.append((float(r[1]) * k, float(r[2]) * k))
                    elif r[0] == "OC":
                        pts += _arco(*pts[-1], float(r[1]) * k, float(r[2]) * k, float(r[3]) * k, float(r[4]) * k, r[5] == "Y")
                    elif r[0] == "OE":
                        if len(pts) > 2:
                            (item[6] if buraco else item[3]).append(pts)
                    elif r[0] == "SE":
                        break
            feitos.append(item)
        return feitos, nomes

    @staticmethod
    def largura(s, u):
        m = re.match(r"(?:r|s|rect|oval)([\d.]+)(?:x([\d.]+))?", s.lower())
        return min(float(m[1]), float(m[2] or m[1])) * u if m else 0.1

    # ---------- montagem ----------
    def montar(self):
        blocos = _estrutura(self.a["matrix/matrix"])
        passos = [d.get("NAME", "").lower() for t, d in blocos if t == "STEP"]
        # painel repete a placa; quem tem peças e redes é a placa
        passo = next((s for s in passos if f"steps/{s}/eda/data" in self.a), None) or next((s for s in passos if f"steps/{s}/profile" in self.a), None)
        if passo is None:
            raise ErroDeLeitura(T("Este ODB++ não contém a placa (pasta steps)."))
        b = self.base = f"steps/{passo}/"
        mat = sorted((d for t, d in blocos if t == "LAYER" and d.get("CONTEXT", "BOARD").upper() == "BOARD"), key=lambda d: int(d.get("ROW", 0) or 0))
        eh_cobre = lambda d: d.get("TYPE", "").upper() in ("SIGNAL", "POWER_GROUND", "MIXED")
        self.at = {d["NAME"].lower(): _attrs(self.a.get(f"{b}layers/{d['NAME'].lower()}/attrlist", "")) for d in mat}
        cobres = [d["NAME"] for d in mat if eh_cobre(d)]
        if not cobres:
            raise ErroDeLeitura(T("Este ODB++ não tem camada de cobre."))
        camadas, esp = self.empilhamento(mat, eh_cobre)
        redes, pino_de = self.redes(f"{b}eda/data")
        tri, pads, malhas, furos, seri, tinta = [], [], [], [], [], []
        contorno, recortes = self.perfil(f"{b}profile")
        for d in mat:
            n = d["NAME"]
            t = self.a.get(f"{b}layers/{n.lower()}/features")
            if not t:
                continue
            tipo = d.get("TYPE", "").upper()
            if eh_cobre(d):
                self.cobre(n, t, redes.get(n.lower(), {}), pino_de.get(n.lower(), {}), tri, pads, malhas, d.get("POLARITY", "").upper() == "NEGATIVE", contorno)
            elif tipo == "DRILL":
                self.furacao(n, t, redes.get(n.lower(), {}), furos)
            elif tipo == "SILK_SCREEN":
                lado = "topo" if int(d.get("ROW", 0) or 0) < min(int(q["ROW"]) for q in mat if eh_cobre(q)) else "base"
                for i in self.desenho(t)[0]:
                    if i[0] in "LA" and i[2]:
                        seri.append((lado, max(i[4], .05), i[3]))
                    elif i[0] in "PS" and i[2]:
                        tinta += [(lado, q) for q in i[3]]
        pecas = self.pecas(cobres, pads)
        if not pads and not tri:
            raise ErroDeLeitura(T("O ODB++ foi lido, mas não contém cobre. Confira a exportação."))
        if not pecas:
            self.avisos.append(T("Este ODB++ não contém os componentes. Na exportação, inclua componentes e redes."))
        if not contorno:
            self.avisos.append(T("O arquivo não informa o contorno da placa: foi adotado um retângulo em torno do cobre."))
            xs, ys = [p.x for p in pads] + [q.x1 for q in tri], [p.y for p in pads] + [q.y1 for q in tri]
            x0, y0, x1, y1 = min(xs) - 2, min(ys) - 2, max(xs) + 2, max(ys) + 2
            contorno = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
        info = _attrs(self.a.get("misc/info", ""))
        return Placa(info.get("job_name") or passo, self.caminho, camadas, esp, contorno, tri, pads, malhas, furos, pecas, seri, self.avisos, recortes, tinta)

    def medida(self, n, chave):
        """Espessura em mm. A unidade varia de programa para programa: escolhe a que dá uma camada possível."""
        try:
            v = float(self.at.get(n.lower(), {}).get(chave, 0))
        except ValueError:
            return 0.0
        if v <= 0:
            return 0.0
        mm = _escala(self.a.get(f"{self.base}layers/{n.lower()}/attrlist", ""), self.padrao) == 1.0
        return v if mm and v < 5 else v / 1000 if mm else v * 25.4 if v < 0.25 else v * 0.0254

    def empilhamento(self, mat, eh_cobre):
        saida, falta = [], False
        entre = []
        i0, i1 = min(k for k, d in enumerate(mat) if eh_cobre(d)), max(k for k, d in enumerate(mat) if eh_cobre(d))
        for d in mat[i0:i1 + 1]:
            n = d["NAME"]
            if eh_cobre(d):
                if saida:
                    e = sum(x[0] for x in entre)
                    # alguns programas põem a espessura do isolante na própria camada de cobre
                    e = e or self.medida(saida[-1].nome, ".layer_dielectric")
                    ers = [x[1] for x in entre if x[1]]
                    falta |= e <= 0
                    saida.append(Camada(f"isolante {len(saida) // 2 + 1}", "isolante", e, ers[0] if ers else 4.5, entre[0][2] if entre else "FR4"))
                    entre = []
                try:
                    oz = float(self.at.get(n.lower(), {}).get(".copper_weight", 0))
                except ValueError:
                    oz = 0
                saida.append(Camada(n, "cobre", 0.035 * oz if 0 < oz < 12 else 0.035))
            elif d.get("TYPE", "").upper() == "DIELECTRIC":
                try:
                    er = float(self.at.get(n.lower(), {}).get(".dielectric_constant", 0))
                except ValueError:
                    er = 0
                entre.append((self.medida(n, ".layer_dielectric"), er if er > 1 else None, n))
        if falta:
            iso = [c for c in saida if c.tipo == "isolante"]
            total = 1.6
            for t in [v for k, v in self.a.items() if k.endswith("/tools")]:
                m = re.search(r"^THICKNESS\s*=\s*([\d.]+)", t, re.M)
                if m and float(m[1]) > 0:
                    v = float(m[1])
                    total = v * .0254 if _escala(t, self.padrao) == 25.4 else v / 1000 if v > 20 else v
            for c in iso:
                c.espessura = max(total - .035 * (len(iso) + 1), .1) / len(iso)
            self.avisos.append(T("O arquivo não informa a espessura dos isolantes: {0} mm foram divididos igualmente, em FR4.", numero(total)))
        return saida, sum(c.espessura for c in saida)

    def redes(self, caminho):
        """{camada: {índice do desenho: rede}} e {camada: {índice: (lado, nº da peça, nº do pino)}}"""
        saida, pinos, camadas, rede, toe = {}, {}, [], "", None
        for l in self.a.get(caminho, "").splitlines():
            if l.startswith("FID "):
                p = l.split()
                if len(p) > 3 and p[2].isdigit() and int(p[2]) < len(camadas):
                    c = camadas[int(p[2])]
                    i = int(p[3])
                    saida.setdefault(c, {})[i] = rede
                    if toe and p[1] == "C":
                        pinos.setdefault(c, {})[i] = toe
            elif l.startswith("SNT "):
                p = l.split(";")[0].split()
                toe = (p[2], int(p[3]), int(p[4])) if p[1] == "TOP" and len(p) > 4 else None
            elif l.startswith("NET "):
                rede = l[4:].split(";")[0].strip()
                self.nomes_rede.append(rede)
                rede = "" if rede.upper() in ("$NONE$", "NONE") else rede
                toe = None
            elif l.startswith("LYR "):
                camadas = l[4:].lower().split()
                self.nomes_rede = []
            elif l.startswith("PKG "):
                break
        self.pacotes(caminho)
        return saida, pinos

    nomes_rede = []

    def pacotes(self, caminho):
        """[(nome, [x0, y0, x1, y1])] na ordem do arquivo."""
        t = self.a.get(caminho, "")
        k = _escala(t, self.padrao)
        self.pac = []
        for m in re.finditer(r"^PKG (.+?) ([-\d.eE+]+) ([-\d.eE+]+) ([-\d.eE+]+) ([-\d.eE+]+) ([-\d.eE+]+)\s*(?:;.*)?$", t, re.M):
            self.pac.append((m[1].strip(), [float(m[i]) * k for i in range(3, 7)]))

    def perfil(self, caminho):
        t = self.a.get(caminho)
        if not t:
            return [], []
        ilhas = [q for i in self.desenho(t)[0] if i[0] == "S" for q in i[3]]
        furos = [q for i in self.desenho(t)[0] if i[0] == "S" for q in i[6]]
        if not ilhas:
            return [], []
        a = max((Polygon(q).buffer(0) for q in ilhas), key=lambda g: g.area)
        a = max(getattr(a, "geoms", [a]), key=lambda g: g.area)
        return list(a.exterior.coords)[:-1], furos

    def cobre(self, n, t, rede, pino, tri, pads, malhas, negativa, contorno):
        itens, _ = self.desenho(t)
        placa = Polygon(contorno).buffer(0) if contorno else None
        if negativa and placa is not None:
            # plano em negativo: o desenho é o que foi tirado
            corta = [LineString(i[3]).buffer(max(i[4] / 2, .01)) if i[0] in "LA" else unary_union([Polygon(q).buffer(0) for q in i[3]]) for i in itens if i[3]]
            r = max((list(rede.values()).count(v), v) for v in set(rede.values()))[1] if rede else ""
            for q in _poligonos(placa.difference(unary_union(corta))):
                malhas.append(Malha(n, r, *q))
            return
        novas, corte = [], []
        for c, i, pos, forma, w, _, buracos, xy in itens:
            r = rede.get(i, "")
            if not pos:
                corte.append((len(novas), LineString(forma).buffer(max(w / 2, .01)) if c in "LA" else unary_union([Polygon(q).buffer(0) for q in forma]) if forma else Polygon()))
            elif c in "LA":
                tri += [Trilha(n, r, *a, *b, w) for a, b in zip(forma, forma[1:]) if w > 0]
            elif c == "P":
                for q in forma:
                    pads.append(Pad(n, r, *xy, q, pino.get(i, ""), ""))
            elif c == "S":
                for q in forma:
                    novas.append((r, Polygon(q, [h for h in buracos if len(h) > 2]).buffer(0)))
        for k, (r, g) in enumerate(novas):
            tira = [q for j, q in corte if j > k and not q.is_empty and q.intersects(g)]
            for q in _poligonos(g.difference(unary_union(tira)) if tira else g):
                malhas.append(Malha(n, r, *q))

    def furacao(self, n, t, rede, furos):
        itens, nomes = self.desenho(t)
        qual = next((k for k, v in nomes.items() if v == ".drill"), None)
        ferr = {}
        for tp, d in _estrutura(self.a.get(f"{self.base}layers/{n.lower()}/tools", "")):
            for k in ("DRILL_SIZE", "FINISH_SIZE"):
                if d.get(k):
                    ferr[round(float(d[k]), 1)] = d.get("TYPE", "")
        for c, i, pos, forma, w, at, _, xy in itens:
            if c in "LA" and len(forma) > 1:
                furos.append(Furo((forma[0][0] + forma[-1][0]) / 2, (forma[0][1] + forma[-1][1]) / 2, w, "RASGO", rede.get(i, "")))
            if c != "P" or w <= 0:
                continue
            tp = {"0": "PLATED", "1": "NONPLATED", "2": "VIA"}.get(at.get(qual, "")) if qual else None
            tp = tp or {"NON_PLATED": "NONPLATED", "VIA": "VIA"}.get(ferr.get(round(w / .0254, 1), "").upper(), "PLATED" if ferr else "VIA")
            furos.append(Furo(*xy, w, tp, rede.get(i, "")))

    def pecas(self, cobres, pads):
        lista = {"T": {}, "B": {}}
        for lado, arq in (("T", "comp_+_top"), ("B", "comp_+_bot")):
            t = self.a.get(f"{self.base}layers/{arq}/components") or self.a.get(f"{self.base}layers/{arq}/features") or ""
            k, i, at = _escala(t, self.padrao), -1, None
            for l in t.splitlines():
                if l.startswith("CMP "):
                    p = l.split(";")[0].split()
                    i += 1
                    at = lista[lado][i] = dict(pac=int(p[1]), x=float(p[2]) * k, y=float(p[3]) * k, rot=float(p[4]), esp=p[5] == "M", ref=p[6], parte=" ".join(p[7:]), prp={}, pinos=[])
                elif at and l.startswith("PRP "):
                    m = re.match(r"PRP (.+?) '(.*)'", l)
                    if m:
                        at["prp"].setdefault(m[1].strip().lower(), m[2].strip())
                elif at and l.startswith("TOP "):
                    p = l.split(";")[0].split()
                    r = self.nomes_rede[int(p[6])] if p[6].isdigit() and int(p[6]) < len(self.nomes_rede) else ""
                    at["pinos"].append((float(p[2]) * k, float(p[3]) * k, p[8] if len(p) > 8 else str(int(p[1]) + 1), "" if r.upper() in ("$NONE$", "NONE") else r))
                elif at and l.startswith(("CPN ", "DSC ", "MPN ")):
                    at.setdefault(l[:3], l[4:].strip().strip("'"))
        saida, dono = {}, {}
        for lado in "TB":
            for i, c in lista[lado].items():
                ref, k = c["ref"], 2
                while ref in saida:
                    ref = f"{c['ref']}#{k}"
                    k += 1
                dono[lado, i] = ref
                nome, cx = self.pac[c["pac"]] if 0 <= c["pac"] < len(self.pac) else ("", None)
                q = c["prp"]
                valor, cod = (next((q[x] for x in xs if q.get(x)), "") for xs in (CORPO_VALOR, CORPO_CODIGO))
                passivo = re.match(r"(R|C|L|FB|D|LED)\d", ref)
                v = (valor or cod) if passivo else (cod if re.search(r"[A-Za-z]", cod) else "") or valor or cod
                v = v or c.get("MPN") or c["parte"] or nome
                desc = " · ".join(dict.fromkeys(x for x in (q.get("description", c.get("DSC", "")), q.get("part_label", ""), valor if valor != v else "", c["parte"] if c["parte"] != v else "") if x))
                corpo = _por([(cx[0], cx[1]), (cx[2], cx[1]), (cx[2], cx[3]), (cx[0], cx[3])], c["x"], c["y"], c["rot"], c["esp"], 1.0) if cx else []
                saida[ref] = Peca(ref, v, nome, desc[:200], c["x"], c["y"], -c["rot"] % 360, "base" if lado == "B" else "topo", corpo, {p: r for _, _, p, r in c["pinos"]})
        # cada pad sabe a sua peça pelo eda/data; quem não sabe é achado pela posição do pino
        cam = {"T": cobres[0], "B": cobres[-1]}
        for p in pads:
            if p.peca:
                l, i, j = p.peca
                c = lista.get(l, {}).get(i)
                p.peca = dono.get((l, i), "")
                p.pino = c["pinos"][j][2] if c and j < len(c["pinos"]) else ""
                if c and j < len(c["pinos"]) and not p.rede:
                    p.rede = c["pinos"][j][3]
        com = {(p.peca, p.pino) for p in pads if p.peca}
        for l in "TB":
            alvo = [p for p in pads if p.camada == cam[l] and not p.peca and len(p.contorno) > 2]
            if not alvo:
                continue
            formas = [Polygon(p.contorno).buffer(0) for p in alvo]
            arv = STRtree(formas)
            from shapely.geometry import Point
            for i, c in lista[l].items():
                for x, y, pino, r in c["pinos"]:
                    if (dono[l, i], pino) not in com:
                        for k in arv.query(Point(x, y), predicate="intersects"):
                            if not alvo[k].peca and (not alvo[k].rede or not r or alvo[k].rede == r):
                                alvo[k].peca, alvo[k].pino, alvo[k].rede = dono[l, i], pino, alvo[k].rede or r
                                break
        return saida


def _por(pts, x, y, ang, esp, f):
    """Coloca no lugar. No ODB++ o giro é no sentido horário e o espelho vem depois dele."""
    a = math.radians(-ang)
    c, s, m = math.cos(a), math.sin(a), -1 if esp else 1
    return [(x + m * f * (p * c - q * s), y + f * (p * s + q * c)) for p, q in pts]


def _poligonos(g):
    return [(list(q.exterior.coords)[:-1], [list(r.coords)[:-1] for r in q.interiors]) for q in getattr(g, "geoms", [g]) if q.geom_type == "Polygon" and q.area > 1e-4]
