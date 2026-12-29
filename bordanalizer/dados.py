"""O que os painéis mostram sobre o item clicado: componente, rede e as medidas do cobre. Só leitura da placa."""
from __future__ import annotations

import math
import re

from shapely.geometry import Point

from .geometria import _area
from .idioma import T, numero
from .pecas import NOMES, eh_gnd, sem_conexao

def ordem(t):
    """U2 antes de U10; pino 2 antes de pino 10; A1 antes de B1."""
    return [int(x) if x.isdigit() else x for x in re.split(r"(\d+)", str(t))]


def mm(v, casas=2):
    return T("{0} mm", numero(v, casas))


def y_do_arquivo(placa, y):
    """O Y como o programa de origem mostra: no KiCad ele cresce para baixo."""
    return round(-y if placa.y_invertido else y, 4) + 0.0


def papel(rede, cat):
    if eh_gnd(rede):
        return "GND"
    return T("Alimentação") if rede in cat.alimentacao else T("Sinal")


def componente(placa, cat, ref, nomes_esquema=None):
    p = placa.pecas[ref]
    nomes = {**(nomes_esquema or {}), **p.nomes_pinos}
    onde = {}
    for q in placa.pads_de(ref):
        onde.setdefault(q.pino, [round(q.x, 3), round(q.y, 3)])
    pinos = [dict(n=n, nome=nomes.get(n, ""), rede="" if sem_conexao(r) else r, x=onde.get(n, [None, None])[0], y=onde.get(n, [None, None])[1]) for n, r in sorted(p.pinos.items(), key=lambda k: ordem(k[0]))]
    linhas = [(T("Tipo"), T(NOMES.get(cat.tipo.get(ref), "Componente")))]
    if p.encapsulamento:
        linhas.append((T("Encapsulamento"), p.encapsulamento))
    if p.descricao and p.descricao != p.valor:
        linhas.append((T("Descrição"), p.descricao))
    linhas += [(T("Face"), T("De cima") if p.lado == "topo" else T("De baixo")), (T("Posição"), f"X {numero(p.x, 2)} · Y {numero(y_do_arquivo(placa, p.y), 2)} mm"), (T("Rotação"), f"{numero(p.rotacao, 1)}°")]
    if not p.montada:
        linhas.append((T("Montagem"), T("Não montar (DNP)")))
    return dict(classe="peca", ref=ref, valor=p.valor, lado=p.lado, linhas=linhas, pinos=pinos, ligados=sum(1 for q in pinos if q["rede"]))


def _perto(x, y, t):
    """Distância do ponto ao eixo da trilha."""
    dx, dy = t.x2 - t.x1, t.y2 - t.y1
    q = dx * dx + dy * dy
    k = max(0.0, min(1.0, ((x - t.x1) * dx + (y - t.y1) * dy) / q)) if q else 0.0
    return math.hypot(x - t.x1 - k * dx, y - t.y1 - k * dy)


def ponto_clicado(placa, rede, x, y, camada):
    """O que há da rede embaixo do clique: pino de componente, via, trilha ou plano."""
    aqui = Point(x, y)
    pads = [q for q in placa.pads_da(rede) if q.camada == camada and len(q.contorno) >= 3]
    for q in sorted(pads, key=lambda q: math.hypot(q.x - x, q.y - y))[:4]:
        area = _area(q.contorno)
        if area.distance(aqui) <= 0.04:
            if q.peca:
                return dict(tipo="pino", texto=T("Pino {0} do {1}", q.pino, q.peca), ref=q.peca, pino=q.pino)
            a, _, c, _ = area.bounds
            return dict(tipo="via", texto=T("Via de {0}", mm(c - a)))
    trilhas = [t for t in placa.trilhas_de(rede) if t.camada == camada]
    if trilhas:
        t = min(trilhas, key=lambda t: _perto(x, y, t))
        if _perto(x, y, t) <= t.largura / 2 + 0.08:
            return dict(tipo="trilha", texto=T("Trilha de {0} de largura", mm(t.largura, 3)), largura=round(t.largura, 4))
    if any(m.camada == camada for m in placa.malhas_da(rede)):
        return dict(tipo="plano", texto=T("Plano de cobre"))
    return None


def rede(placa, cat, nome, x=None, y=None, camada=None):
    cobres = [c.nome for c in placa.cobres]
    trilhas, malhas = placa.trilhas_de(nome), placa.malhas_da(nome)
    por = {}
    for ref, p in placa.pecas.items():
        meus = [n for n, r in p.pinos.items() if r == nome]
        if meus:
            por[ref] = sorted(meus, key=ordem)
    ligacoes = [dict(ref=r, valor=placa.pecas[r].valor, pinos=[dict(n=n, nome=placa.pecas[r].nomes_pinos.get(n, "")) for n in por[r]]) for r in sorted(por, key=ordem)]
    camadas = []
    for c in cobres:
        t = [q for q in trilhas if q.camada == c]
        m = [q for q in malhas if q.camada == c]
        if not t and not m:
            continue
        larg = sorted({round(q.largura, 3) for q in t})
        area = sum(_area(q.pontos, q.recortes).area for q in m)
        camadas.append(dict(camada=c, trilhas=len(t), comprimento=round(sum(math.hypot(q.x2 - q.x1, q.y2 - q.y1) for q in t), 2), larguras=larg, plano=round(area, 1)))
    vias = {(round(q.x, 2), round(q.y, 2)) for q in placa.pads_da(nome) if not q.peca}
    total = sum(c["comprimento"] for c in camadas)
    larg = sorted({w for c in camadas for w in c["larguras"]})
    medidas = dict(comprimento=round(total, 2), camadas=camadas, vias=len(vias), larguras=larg)
    clicado = ponto_clicado(placa, nome, x, y, camada) if x is not None and camada in cobres else None
    if clicado:
        clicado["camada"] = camada
    alim = nome in cat.alimentacao
    return dict(classe="rede", ref=nome, papel=papel(nome, cat), alimentacao=alim, tensao=cat.alimentacao.get(nome) if alim else None, ligacoes=ligacoes, pinos=sum(len(v) for v in por.values()), medidas=medidas, clicado=clicado)
