"""Estruturas da placa. Tudo em milímetros, com Y para cima (como no IPC-2581)."""
from __future__ import annotations

from dataclasses import dataclass, field
from functools import cached_property


@dataclass
class Camada:
    nome: str
    tipo: str            # "cobre" ou "isolante"
    espessura: float
    er: float | None = None
    material: str = ""


@dataclass
class Trilha:
    camada: str
    rede: str
    x1: float
    y1: float
    x2: float
    y2: float
    largura: float


@dataclass
class Pad:
    camada: str
    rede: str
    x: float
    y: float
    contorno: list       # pontos já girados e na posição final
    peca: str = ""       # vazio quando é uma via
    pino: str = ""


@dataclass
class Malha:
    camada: str
    rede: str
    pontos: list
    recortes: list = field(default_factory=list)


@dataclass
class Furo:
    x: float
    y: float
    diametro: float
    tipo: str            # VIA, PLATED ou NONPLATED
    rede: str = ""


@dataclass
class Peca:
    ref: str
    valor: str
    encapsulamento: str
    descricao: str
    x: float
    y: float
    rotacao: float
    lado: str            # "topo" ou "base"
    contorno: list       # retângulo/contorno do corpo, já na posição final
    pinos: dict = field(default_factory=dict)   # pino -> rede
    montada: bool = True     # False quando está marcada como DNP (não montar)
    modelos: list = field(default_factory=list)   # peças 3D: (arquivo, deslocamento, escala, giro), como no KiCad
    nomes_pinos: dict = field(default_factory=dict)     # pino -> nome no símbolo (VDD, PA3...), quando o arquivo traz
    origem: str = ""            # no Altium: caminho das folhas e código do componente no esquema


@dataclass
class Placa:
    nome: str
    caminho: str
    camadas: list
    espessura: float
    contorno: list
    trilhas: list
    pads: list
    malhas: list
    furos: list
    pecas: dict
    serigrafia: list     # (lado, largura, [pontos])
    avisos: list = field(default_factory=list)
    recortes: list = field(default_factory=list)        # buracos no meio da placa
    tinta: list = field(default_factory=list)           # áreas cheias da serigrafia: (lado, [pontos])

    local: str = ""             # onde o arquivo da placa está, quando ela veio de dentro de um .zip
    negativas: set = field(default_factory=set)         # camadas de cobre calculadas a partir do desenho do vazio
    y_invertido: bool = False   # no arquivo de origem o Y cresce para baixo (KiCad); aqui dentro ele é sempre para cima

    @property
    def cobres(self):
        return [c for c in self.camadas if c.tipo == "cobre"]

    @property
    def redes(self):
        nomes = {t.rede for t in self.trilhas} | {p.rede for p in self.pads} | {m.rede for m in self.malhas}
        return sorted(n for n in nomes if n and not n.lower().startswith("unconnected"))

    # índices por rede e por peça: em placa grande, varrer a lista toda a cada pergunta fica lento
    @cached_property
    def _por_peca(self):
        d = {}
        for p in self.pads:
            if p.peca:
                d.setdefault(p.peca, []).append(p)
        return d

    def _indice(self, nome):
        d = {}
        for x in getattr(self, nome):
            d.setdefault(x.rede, []).append(x)
        return d

    @cached_property
    def _trilhas_por_rede(self):
        return self._indice("trilhas")

    @cached_property
    def _pads_por_rede(self):
        return self._indice("pads")

    @cached_property
    def _malhas_por_rede(self):
        return self._indice("malhas")

    def trilhas_de(self, rede):
        return self._trilhas_por_rede.get(rede, [])

    def pads_da(self, rede):
        return self._pads_por_rede.get(rede, [])

    def malhas_da(self, rede):
        return self._malhas_por_rede.get(rede, [])

    def pads_de(self, ref, pino=None):
        return [p for p in self._por_peca.get(ref, []) if pino is None or p.pino == pino]
