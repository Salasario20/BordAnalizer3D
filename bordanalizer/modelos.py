"""Peças 3D de verdade: acha, para cada peça da placa, o modelo que ela usa no KiCad.

De onde vem, nesta ordem:
1. arquivo STEP da pasta do projeto ou do KiCad instalado (a tela converte uma vez e guarda pronto);
2. biblioteca oficial do KiCad, que já vem dentro do programa (pecas3d.zip).
Se não achar, a peça continua com o desenho simples. Os arquivos são abertos só para leitura.
"""
from __future__ import annotations

import glob
import gzip
import hashlib
import json
import math
import os
import re
import sys
import zipfile
from pathlib import Path

BIBLIOTECA = os.path.join(os.path.dirname(os.path.abspath(__file__)), "pecas3d.zip")
FORMATO = b"M3D1"
MAIOR = 80 * 1024 * 1024        # STEP maior que isso travaria a máquina da pessoa
_DO_KICAD = re.compile(r"^\$[{(](?:KICAD(\d*)_3DMODEL_DIR|KISYS3DMOD|KICAD_USER_3DMODEL_DIR)[})][\\/](.+)$")


def _versao(pasta):
    m = re.search(r"KiCad[\\/](\d+)\.(\d+)", pasta)
    return (int(m.group(1)), int(m.group(2))) if m else (0, 0)


def instalados():
    """Pastas 3dmodels dos KiCad instalados, da versão mais nova para a mais velha."""
    achadas = []
    if sys.platform == "win32":
        for base in {os.environ.get("ProgramFiles"), os.environ.get("ProgramW6432"), os.path.join(os.environ.get("LOCALAPPDATA", ""), "Programs")}:
            if base:
                achadas += glob.glob(os.path.join(glob.escape(base), "KiCad", "*", "share", "kicad", "3dmodels"))
    elif sys.platform == "darwin":
        achadas.append("/Applications/KiCad/KiCad.app/Contents/SharedSupport/3dmodels")
    else:
        achadas.append("/usr/share/kicad/3dmodels")
    return sorted((p for p in achadas if os.path.isdir(p)), key=_versao, reverse=True)


class Biblioteca:
    def __init__(self, caminho=BIBLIOTECA):
        self.zip, self.indice, self.por_nome = None, {}, {}
        try:
            self.zip = zipfile.ZipFile(caminho)
            self.indice = json.loads(self.zip.read("indice.json"))
            self.por_nome = {k.rsplit("/", 1)[-1]: k for k in self.indice}
        except (OSError, KeyError, ValueError, zipfile.BadZipFile):
            pass

    @staticmethod
    def chave(rel):
        """'Resistor_SMD.3dshapes/R_0603_1608Metric.wrl' -> 'resistor_smd/r_0603_1608metric'"""
        p = rel.replace("\\", "/").split("/")
        return "/".join([*(x.removesuffix(".3dshapes") for x in p[:-1]), re.sub(r"\.(step|stp|wrl|stpz)(\.gz)?$", "", p[-1], flags=re.I)]).lower()

    def ler(self, rel):
        nome = self.indice.get(self.chave(rel))
        return self.zip.read(nome) if nome else None

    def do_encapsulamento(self, nome):
        """Footprint oficial sem modelo escolhido: a biblioteca usa o mesmo nome para o footprint e para a peça."""
        n = re.sub(r"_Pad[\d.]+x[\d.]+mm|_HandSolder(ing)?\b", "", nome).lower()
        return self.por_nome.get(nome.lower()) or self.por_nome.get(n)

    def chip(self, p, pads):
        """Resistor, capacitor e LED de dois terminais vindos de outro programa: o tamanho está no nome e o giro sai dos pads."""
        r = re.match(r"(LED|FB|[RCLD])\d", p.ref)
        meio = {q.pino: (q.x, q.y) for q in pads}
        if not r or len(meio) != 2 or not self.indice:
            return None, None
        m = re.search(r"(?<!\d)(01005|0201|0402|0603|0805|1206|1210|1812|2010|2512)(?!\d)", p.encapsulamento)
        k = re.match(r"(?:RES|CAP|IND|LED|DIO)[A-Z]*?(\d{4})X", p.encapsulamento, re.I)
        metr = {"1005": "0402", "1608": "0603", "2012": "0805", "2013": "0805", "3216": "1206", "3225": "1210", "0603": "0201", "5025": "2010", "6332": "2512", "6432": "2512", "4532": "1812"}
        tam = metr.get(k[1]) if k else m[1] if m else None
        led = "led" in f"{p.ref} {p.valor} {p.encapsulamento} {p.descricao}".lower()
        pasta, letra = {"R": ("resistor_smd", "r"), "C": ("capacitor_smd", "c"), "L": ("inductor_smd", "l"), "FB": ("inductor_smd", "l"), "LED": ("led_smd", "led"), "D": ("led_smd", "led") if led else ("diode_smd", "d")}[r[1]]
        nome = next((n for n in self.indice if tam and re.fullmatch(rf"{pasta}/{letra}_{tam}_\d+metric", n)), None)
        if not nome:
            return None, None
        a, b = (meio[q] for q in sorted(meio))
        return nome, ((a[0] + b[0]) / 2, (a[1] + b[1]) / 2, math.degrees(math.atan2(b[1] - a[1], b[0] - a[0])))

    def fechar(self):
        if self.zip:
            self.zip.close()


def _step(caminho):
    """O arquivo STEP ao lado do pedido: o KiCad antigo aponta para .wrl, mas quase sempre há um .step junto."""
    base = re.sub(r"\.(wrl|step|stp|stpz)(\.gz)?$", "", caminho, flags=re.I)
    for c in (caminho, *(base + e for e in (".step", ".stp", ".STEP", ".step.gz", ".stpz"))):
        if re.search(r"\.(step|stp|stpz|step\.gz)$", c, re.I) and os.path.isfile(c) and os.path.getsize(c) <= MAIOR:
            return c
    return None


class Modelos:
    """Monta o pacote de peças 3D de uma placa."""

    def __init__(self, guarda, pasta, biblioteca=BIBLIOTECA, kicads=None):
        self.guarda, self.pasta, self.biblioteca = os.path.join(guarda, "pecas3d"), pasta, biblioteca
        self.kicads = kicads
        self.pedidos = set()

    def _achar(self, modelo, projeto, kicads):
        """(arquivo STEP ou None, nome na biblioteca ou None)"""
        m = _DO_KICAD.match(modelo)
        if m:
            rel, v = m.group(2), m.group(1)
            ordem = sorted(kicads, key=lambda p: str(_versao(p)[0]) != v)      # primeiro a versão que a placa pede
            return next((s for s in (_step(os.path.join(p, *re.split(r"[\\/]", rel))) for p in ordem) if s), None), rel
        c = re.sub(r"\$[{(]KIPRJMOD[})]", lambda _: projeto, modelo)
        c = re.sub(r"\$[{(](\w+)[})]", lambda x: os.environ.get(x.group(1), x.group(0)), c)
        if c.startswith(("\\\\", "//")) or "://" in c:
            return None, None                                                   # nada de rede: o caminho vem de dentro do arquivo
        rel = re.search(r"([^\\/]+\.3dshapes[\\/][^\\/]+)$", c)
        return _step(c if os.path.isabs(c) else os.path.join(projeto, c)), rel.group(1) if rel else None

    def _guardado(self, arquivo):
        e = os.stat(arquivo)
        ch = hashlib.sha256(f"{FORMATO}|{os.path.normcase(os.path.abspath(arquivo))}|{e.st_size}|{e.st_mtime_ns}".encode()).hexdigest()[:32]
        try:
            with open(os.path.join(self.guarda, ch + ".bin"), "rb") as f:
                b = f.read()
            return ch, b if b[:4] == FORMATO else None
        except OSError:
            return ch, None

    def preparar(self, placa):
        projeto, kicads = os.path.dirname(os.path.abspath(placa.caminho)), instalados() if self.kicads is None else self.kicads
        bib, ids, prontos, converter, usos, pacote = Biblioteca(self.biblioteca), {}, [], [], [], bytearray()
        do_kicad = placa.caminho.lower().endswith(".kicad_pcb")
        try:
            for ref, p in placa.pecas.items():
                meus = []
                modelos = p.modelos
                if not modelos and p.pinos and (p.lado == "topo" or do_kicad):
                    achado = bib.do_encapsulamento(p.encapsulamento)
                    modelos = [("${KISYS3DMOD}/" + achado, [0, 0, 0], [1, 1, 1], [0, 0, 0])] if achado else []
                lugar = (p.x, p.y, p.rotacao)
                if not modelos:
                    achado, onde = bib.chip(p, placa.pads_de(ref))
                    if achado:
                        modelos, lugar = [("${KISYS3DMOD}/" + achado, [0, 0, 0], [1, 1, 1], [0, 0, 0])], onde
                for caminho, desloca, escala, gira in modelos:
                    if caminho not in ids:
                        ids[caminho] = i = len(ids)
                        arq, rel = self._achar(caminho, projeto, kicads)
                        ch, dado = self._guardado(arq) if arq else (None, None)
                        if arq and dado is None:
                            converter.append(dict(id=i, chave=ch, url=Path(self._aberto(arq, ch)).as_uri()))
                            self.pedidos.add(ch)
                        if dado is None and rel:
                            dado = bib.ler(rel)
                        if dado is not None:
                            prontos.append([i, len(pacote), len(dado)])
                            pacote += dado
                        elif not arq:
                            ids[caminho] = None
                    if ids[caminho] is not None:
                        meus.append(dict(id=ids[caminho], d=desloca, e=escala, g=gira))
                if meus:
                    usos.append(dict(ref=ref, x=lugar[0], y=lugar[1], rot=lugar[2], lado=p.lado, modelos=meus))
        finally:
            bib.fechar()
        saida = os.path.join(self.pasta, "pecas3d.bin")
        with open(saida, "wb") as f:
            f.write(pacote or b"\0")
        return dict(url=Path(saida).as_uri(), prontos=prontos, converter=converter, usos=usos)

    def _aberto(self, arq, ch):
        if not arq.lower().endswith((".gz", ".stpz")):
            return arq
        novo = os.path.join(self.pasta, ch + ".step")
        with gzip.open(arq, "rb") as f, open(novo, "wb") as g:
            g.write(f.read(MAIOR))
        return novo

    def guardar(self, chave, dado):
        """Guarda uma peça que a tela acabou de converter. Só aceita as que foram pedidas."""
        if chave not in self.pedidos or dado[:4] != FORMATO:
            return
        os.makedirs(self.guarda, exist_ok=True)
        tmp = os.path.join(self.guarda, chave + ".tmp")
        with open(tmp, "wb") as f:
            f.write(dado)
        os.replace(tmp, os.path.join(self.guarda, chave + ".bin"))
