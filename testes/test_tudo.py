"""Testes do BordAnalizer3D: python -m pytest testes

Os números esperados vêm do próprio arquivo da placa, lidos aqui por um caminho independente do leitor do programa.
"""
import json
import math
import os
import re
import sys

import pytest

RAIZ = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
sys.path.insert(0, RAIZ)
sys.path.insert(0, os.path.join(RAIZ, "tools"))

from bordanalizer import dados, idioma  # noqa: E402
from bordanalizer.cena import montar, profundidades  # noqa: E402
from bordanalizer.ipc2581 import ErroDeLeitura  # noqa: E402
from bordanalizer.modelo import Camada  # noqa: E402
from bordanalizer.sessao import PAINEIS, Sessao  # noqa: E402

AQUI = os.path.dirname(os.path.abspath(__file__))
SNIFFER = os.path.join(AQUI, "Sniffer-CAN.kicad_pcb")
QUATRO = os.path.join(AQUI, "quatro_camadas.kicad_pcb")


@pytest.fixture(autouse=True)
def em_portugues():
    idioma.escolher("pt")
    yield
    idioma.escolher("pt")


@pytest.fixture(scope="module")
def sniffer(tmp_path_factory):
    s = Sessao(str(tmp_path_factory.mktemp("dados")))
    s.abrir(SNIFFER)
    return s


@pytest.fixture(scope="module")
def quatro(tmp_path_factory):
    s = Sessao(str(tmp_path_factory.mktemp("dados4")))
    s.abrir(QUATRO)
    return s


def segmentos_do_arquivo(caminho):
    """(x1, y1, x2, y2, largura, camada, rede) de cada trilha, tirados do texto com expressão regular."""
    with open(caminho, encoding="utf-8") as f:
        t = f.read()
    achados = re.findall(r'\(segment\s+\(start ([-\d.]+) ([-\d.]+)\)\s+\(end ([-\d.]+) ([-\d.]+)\)\s+\(width ([\d.]+)\)\s+\(layer "([^"]+)"\)\s+\(net "([^"]*)"\)', t)
    return [(float(a), float(b), float(c), float(d), float(w), cam, rede) for a, b, c, d, w, cam, rede in achados]


# ---------- leitura e cena ----------
def test_abre_e_resume(sniffer):
    r = sniffer.resumo()
    assert r["nome"] == "Sniffer-CAN" and r["camadas"] == ["F.Cu", "B.Cu"]
    assert abs(r["espessura"] - 1.6) < 1e-6 and r["largura"] > 20 and r["altura"] > 20
    assert ["U2", "TJA1051T-3"] in [list(p) for p in r["pecas"]] and "/CAN_TX" in r["redes"]


def test_cena_traz_todas_as_camadas(quatro):
    c = montar(quatro.placa, quatro.geo)
    assert [k["nome"] for k in c["camadas"]] == ["F.Cu", "In1.Cu", "In2.Cu", "B.Cu"]
    com_cobre = {k["ordem"] for k in c["cobre"]}
    assert com_cobre == {0, 1, 2, 3}, "as camadas de dentro têm de ir para a tela"
    assert {(k["ordem"], k["rede"]) for k in c["cobre"]} >= {(1, "GND"), (2, "/SINAL")}
    json.dumps(c)       # tem de caber no JSON que a tela lê


def test_profundidade_segue_a_pilha_do_arquivo(quatro):
    p = profundidades(quatro.placa)
    assert p[0] == 0 and p[-1] == pytest.approx(1.6)
    # núcleo de 1,06 mm entre as camadas de dentro e prepreg de 0,2 mm nas pontas: as de dentro ficam perto das faces
    assert p[1] < 0.3 and p[2] > 1.3 and p == sorted(p)


def test_profundidade_sem_pilha_divide_por_igual():
    class Falsa:
        espessura = 1.6
        camadas = [Camada(n, "cobre", 0.0) for n in ("A", "B", "C")]
        cobres = camadas
    assert profundidades(Falsa()) == [0.0, 0.8, 1.6]


def test_vias_levam_a_rede(quatro):
    furos = montar(quatro.placa, quatro.geo)["furos"]
    assert len(furos) == 2 and all(f[3] == "/SINAL" for f in furos)


def test_pecas_das_duas_faces(quatro):
    lados = {p["ref"]: p["lado"] for p in montar(quatro.placa, quatro.geo)["pecas"]}
    assert lados == {"R1": "topo", "R2": "base"}


# ---------- dados do componente ----------
def test_componente_lista_pinos_e_redes(sniffer):
    sniffer.esquema()
    d = sniffer.peca("U2")
    pinos = {p["n"]: (p["nome"], p["rede"]) for p in d["pinos"]}
    assert d["valor"] == "TJA1051T-3" and len(pinos) == 8
    assert pinos["1"] == ("TXD", "/CAN_TX") and pinos["4"] == ("RXD", "/CAN_RX") and pinos["2"] == ("GND", "GND")
    assert all(p["x"] is not None for p in d["pinos"])
    assert [p["n"] for p in d["pinos"]] == [str(i) for i in range(1, 9)], "pinos em ordem numérica, não alfabética"


def test_posicao_igual_a_do_kicad(sniffer):
    with open(SNIFFER, encoding="utf-8") as f:
        t = f.read()
    m = re.search(r'\(footprint "[^"]*"\s+\(layer "[^"]+"\)\s+\(uuid "[^"]+"\)\s+\(at ([-\d.]+) ([-\d.]+)[^)]*\)(?:\s+\((?:descr|tags) "[^"]*"\))*\s+\(property "Reference" "U2"', t)
    assert m, "o teste não achou o U2 no arquivo"
    pos = dict(sniffer.peca("U2")["linhas"])["Posição"]
    x, y = (float(v.replace(",", ".")) for v in re.match(r"X ([-\d,]+) · Y ([-\d,]+) mm", pos).groups())
    assert (x, y) == (pytest.approx(float(m.group(1)), abs=0.006), pytest.approx(float(m.group(2)), abs=0.006))


def test_componente_que_nao_existe(sniffer):
    with pytest.raises(ErroDeLeitura):
        sniffer.peca("U999")


# ---------- dados da rede ----------
@pytest.mark.parametrize("rede", ["/CAN_TX", "+3.3V", "GND", "+5V"])
def test_medidas_da_rede_batem_com_o_arquivo(sniffer, rede):
    meus = [s for s in segmentos_do_arquivo(SNIFFER) if s[6] == rede]
    assert meus, "o teste não achou trilhas dessa rede no arquivo"
    m = sniffer.rede(rede)["medidas"]
    assert m["comprimento"] == pytest.approx(sum(math.hypot(c - a, d - b) for a, b, c, d, *_ in meus), abs=0.02)
    assert m["larguras"] == sorted({round(s[4], 3) for s in meus})
    for k in m["camadas"]:
        da_camada = [s for s in meus if s[5] == k["camada"]]
        assert k["trilhas"] == len(da_camada)
        assert k["comprimento"] == pytest.approx(sum(math.hypot(c - a, d - b) for a, b, c, d, *_ in da_camada), abs=0.02)


def test_rede_diz_para_onde_vai(sniffer):
    d = sniffer.rede("/CAN_TX")
    assert [(l["ref"], [p["n"] for p in l["pinos"]]) for l in d["ligacoes"]] == [("U2", ["1"]), ("U5", ["48"])]
    assert d["pinos"] == 2 and d["papel"] == "Sinal"


def test_papel_das_redes(sniffer):
    assert sniffer.rede("GND")["papel"] == "GND"
    a = sniffer.rede("+3.3V")
    assert a["papel"] == "Alimentação" and a["tensao"] == pytest.approx(3.3)


def test_rede_em_quatro_camadas(quatro):
    m = quatro.rede("/SINAL")["medidas"]
    assert [k["camada"] for k in m["camadas"]] == ["F.Cu", "In2.Cu", "B.Cu"] and m["vias"] == 2
    assert m["comprimento"] == pytest.approx(3.175 + 4 + 4 + math.hypot(1.175, 4), abs=0.02)
    plano = quatro.rede("GND")["medidas"]["camadas"][0]
    assert plano["camada"] == "In1.Cu" and plano["trilhas"] == 0 and plano["plano"] == pytest.approx(28 * 18, rel=0.01)


def test_ponto_clicado(quatro, sniffer):
    assert quatro.rede("/SINAL", 116, -114, "In2.Cu")["clicado"]["tipo"] == "trilha"
    assert quatro.rede("/SINAL", 116, -114, "In2.Cu")["clicado"]["largura"] == pytest.approx(0.2)
    assert quatro.rede("/SINAL", 114, -110, "F.Cu")["clicado"]["tipo"] == "via"
    assert quatro.rede("GND", 105, -105, "In1.Cu")["clicado"]["tipo"] == "plano"
    p = sniffer.placa.pads_de("U2", "3")[0]
    c = sniffer.rede("+5V", p.x, p.y, p.camada)["clicado"]
    assert (c["tipo"], c["ref"], c["pino"], c["camada"]) == ("pino", "U2", "3", "F.Cu")
    assert quatro.rede("/SINAL", 116, -114, "camada que não existe")["clicado"] is None


def test_ordem_natural():
    assert sorted(["U10", "U2", "C1", "U1"], key=dados.ordem) == ["C1", "U1", "U2", "U10"]
    assert sorted(["B1", "A10", "A2"], key=dados.ordem) == ["A2", "A10", "B1"]


# ---------- esquema ----------
def test_esquema_acha_o_arquivo_e_cruza(sniffer):
    d = sniffer.esquema()
    assert d["arquivo"] == "Sniffer-CAN.kicad_sch" and d["comuns"] >= 40 and not d["estranho"]
    u2 = [p for f in d["folhas"] for p in f["pecas"] if p["r"] == "U2"][0]
    assert {n[2]: n[3] for n in u2["n"]}["1"] == "/CAN_TX"
    assert "nomes_pinos" not in d, "os nomes dos pinos ficam na sessão, não vão para a tela"


def test_esquema_de_outro_projeto_e_recusado(quatro):
    with pytest.raises(ErroDeLeitura):
        quatro.esquema(os.path.join(AQUI, "Sniffer-CAN.kicad_sch"))


def test_esquema_de_outro_projeto_na_mesma_pasta_nao_e_usado(quatro):
    # ao lado desta placa só há o esquema do Sniffer-CAN: não é dela, então a placa abre sem esquema e sem mensagem de erro
    assert quatro.esquema() is None


# ---------- o que fica guardado ----------
def test_opcoes_de_fabrica_e_paineis(tmp_path):
    s = Sessao(str(tmp_path))
    op = s.opcoes()
    assert op["paineis"] == PAINEIS and op["esquema"] is True and 0.2 <= op["divisoria"] <= 0.8
    s.opcoes(paineis={"dados": dict(x=0.5, y=0.25, aberto=False, recolhido=True, w=400, h=300), "inventado": dict(x=1)})
    p = Sessao(str(tmp_path)).opcoes()["paineis"]
    assert p["dados"] == dict(x=0.5, y=0.25, aberto=False, recolhido=True, w=400, h=300) and set(p) == set(PAINEIS)


def test_opcoes_com_defeito_voltam_ao_padrao(tmp_path):
    with open(tmp_path / "opcoes.json", "w", encoding="utf-8") as f:
        json.dump(dict(paineis={"dados": dict(x="texto", aberto=3, w=99999)}, escala=40, video="outro", cor=7), f)
    op = Sessao(str(tmp_path)).opcoes()
    assert op["paineis"]["dados"] == PAINEIS["dados"] and op["escala"] == 1.0 and op["video"] == "opengl" and op["cor"] == "azul"


def test_recentes(tmp_path):
    s = Sessao(str(tmp_path))
    s.abrir(QUATRO)
    s.abrir(SNIFFER)
    assert [os.path.basename(c) for c in s.recentes()] == ["Sniffer-CAN.kicad_pcb", "quatro_camadas.kicad_pcb"]


def test_nada_e_gravado_ao_lado_da_placa(tmp_path):
    import shutil
    for a in ("Sniffer-CAN.kicad_pcb", "Sniffer-CAN.kicad_sch"):
        shutil.copy(os.path.join(AQUI, a), tmp_path)
    antes = {a: (os.path.getsize(tmp_path / a), os.stat(tmp_path / a).st_mtime_ns) for a in os.listdir(tmp_path)}
    s = Sessao(str(tmp_path / "dados-do-programa"))
    s.abrir(str(tmp_path / "Sniffer-CAN.kicad_pcb"))
    s.esquema()
    montar(s.placa, s.geo)
    depois = {a: (os.path.getsize(tmp_path / a), os.stat(tmp_path / a).st_mtime_ns) for a in os.listdir(tmp_path) if a != "dados-do-programa"}
    assert depois == antes, "o programa só lê: nenhum arquivo do projeto pode mudar ou aparecer"


# ---------- arquivos recusados ----------
def test_arquivo_falso_e_recusado(tmp_path):
    for nome, conteudo in (("x.kicad_pcb", b"isto nao e uma placa"), ("x.PcbDoc", b"nada"), ("x.brd", b"<html></html>"), ("x.xml", b"<a/>")):
        with open(tmp_path / nome, "wb") as f:
            f.write(conteudo)
        with pytest.raises(ErroDeLeitura):
            Sessao(str(tmp_path / "d")).abrir(str(tmp_path / nome))


# ---------- idiomas ----------
@pytest.mark.parametrize("lingua", ["en", "de"])
def test_tudo_traduzido(lingua):
    import textos
    falta, sobra = textos.faltam(lingua)
    assert not falta and not sobra


@pytest.mark.parametrize("lingua", ["en", "de"])
def test_lacunas_iguais_na_traducao(lingua):
    for pt, outro in idioma.catalogo(lingua).items():
        assert sorted(re.findall(r"\{\d\}", pt)) == sorted(re.findall(r"\{\d\}", outro)), pt


def test_dados_em_ingles(sniffer):
    idioma.escolher("en")
    d = sniffer.peca("U2")
    assert dict(d["linhas"])["Type"] == "CAN transceiver" and dict(d["linhas"])["Side"] == "Top"
    assert sniffer.rede("+3.3V")["papel"] == "Supply"
    assert not idioma.faltando, f"texto sem tradução em uso: {idioma.faltando}"
