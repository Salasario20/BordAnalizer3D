"""Confere se a instalação está inteira: python main.py --autoteste"""
from __future__ import annotations

import os
import tempfile
import traceback

# Placa mínima em polegadas, com dois componentes e duas redes.
MINI = """<?xml version="1.0"?><IPC-2581 revision="C" xmlns="http://webstds.ipc.org/2581">
<Content><DictionaryStandard units="INCH"><EntryStandard id="A"><RectCenter width="0.05" height="0.05"/></EntryStandard></DictionaryStandard></Content>
<Bom name="b"><BomItem OEMDesignNumberRef="x"><RefDes name="U1"/><Characteristics><Textual textualCharacteristicName="Value" textualCharacteristicValue="MISTERIO"/></Characteristics></BomItem></Bom>
<Ecad name="e"><CadHeader units="INCH"/><CadData><Layer name="F.Cu" layerFunction="CONDUCTOR" side="TOP"/>
<Step name="mini"><Profile><Polygon><PolyBegin x="0" y="0"/><PolyStepSegment x="1" y="0"/><PolyStepSegment x="1" y="1"/><PolyStepSegment x="0" y="1"/></Polygon></Profile>
<Component refDes="U1" packageRef="P_1" layerRef="F.Cu"><Location x="0.2" y="0.5"/></Component><Component refDes="J1" packageRef="Terminal_1" layerRef="F.Cu"><Location x="0.8" y="0.5"/></Component>
<LayerFeature layerRef="F.Cu"><Set net="SINAL"><Features><Line startX="0.2" startY="0.5" endX="0.8" endY="0.5"><LineDesc lineWidth="0.01"/></Line></Features>
<Pad><Location x="0.2" y="0.5"/><StandardPrimitiveRef id="A"/><PinRef componentRef="U1" pin="1"/></Pad><Pad><Location x="0.8" y="0.5"/><StandardPrimitiveRef id="A"/><PinRef componentRef="J1" pin="1"/></Pad></Set>
<Set net="+5V"><Features><Line startX="0.2" startY="0.6" endX="0.8" endY="0.6"><LineDesc lineWidth="0.01"/></Line></Features>
<Pad><Location x="0.2" y="0.6"/><StandardPrimitiveRef id="A"/><PinRef componentRef="U1" pin="2"/></Pad><Pad><Location x="0.8" y="0.6"/><StandardPrimitiveRef id="A"/><PinRef componentRef="J1" pin="2"/></Pad></Set></LayerFeature></Step></CadData></Ecad></IPC-2581>"""


def rodar():
    falhas = 0

    def passo(nome, f):
        nonlocal falhas
        try:
            f()
            print(f"[ok]    {nome}")
        except Exception:
            falhas += 1
            print(f"[FALHA] {nome}")
            traceback.print_exc()

    with tempfile.TemporaryDirectory() as d:
        xml = os.path.join(d, "mini.xml")
        with open(xml, "w", encoding="utf-8") as f:
            f.write(MINI)
        from .sessao import Sessao
        s = Sessao(os.path.join(d, "dados"))

        def rust():
            from .nucleo import arvore
            assert arvore('(a "b c" (d 1))') == ["a", "b c", ["d", "1"]]

        def abrir():
            s.abrir(xml)
            assert abs(s.resumo()["largura"] - 25.4) < 0.01 and s.resumo()["redes"] == ["+5V", "SINAL"]

        def cena():
            from .cena import montar
            c = montar(s.placa, s.geo)
            assert len(c["pecas"]) == 2 and len(c["camadas"]) == 1 and c["cobre"]

        def dados():
            assert [p["rede"] for p in s.peca("U1")["pinos"]] == ["SINAL", "+5V"]
            r = s.rede("SINAL")
            assert abs(r["medidas"]["comprimento"] - 0.6 * 25.4) < 0.01 and [l["ref"] for l in r["ligacoes"]] == ["J1", "U1"]

        def tela():
            web = os.path.join(os.path.dirname(os.path.abspath(__file__)), "web")
            for a in ("index.html", "app.js", "estilo.css", "fontes/Inter-500.ttf", "icone.ico"):
                assert os.path.getsize(os.path.join(web, a)) > 500, a
            from PySide6 import QtWebChannel, QtWebEngineWidgets  # noqa: F401

        def formatos():
            import olefile  # noqa: F401 - leitor do Altium
            from .abrir import abrir_placa
            from .ipc2581 import ErroDeLeitura
            falso = os.path.join(d, "x.PcbDoc")
            with open(falso, "wb") as f:
                f.write(b"nada")
            try:
                abrir_placa(falso, d)
            except ErroDeLeitura:
                return
            raise AssertionError("abriu um arquivo falso")

        for nome, f in (("biblioteca em Rust", rust), ("ler a placa", abrir), ("leitores de Altium, Eagle e ODB++", formatos), ("montar o 3D", cena),
                        ("dados do componente e da rede", dados), ("arquivos da tela e Qt", tela)):
            passo(nome, f)
    print("TUDO CERTO" if not falhas else f"{falhas} FALHA(S)")
    return 1 if falhas else 0
