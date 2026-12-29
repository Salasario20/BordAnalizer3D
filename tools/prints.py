"""Abre o programa de verdade, sem monitor, confere o comportamento da tela e grava as imagens da documentação.

Uso (Linux):  xvfb-run -a -s "-screen 0 1700x1000x24" python tools/prints.py [PLACA_DE_4_CAMADAS]
Sem placa de 4 camadas, usa a de testes/. As imagens vão para docs/img/.
"""
import json
import os
import sys
import tempfile
import time

RAIZ = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
sys.path.insert(0, RAIZ)
os.environ.setdefault("QTWEBENGINE_DISABLE_SANDBOX", "1")
os.environ.setdefault("QTWEBENGINE_CHROMIUM_FLAGS", "--use-gl=angle --use-angle=swiftshader --enable-unsafe-swiftshader --ignore-gpu-blocklist")

from PySide6.QtCore import QEventLoop, QTimer  # noqa: E402
from PySide6.QtWidgets import QApplication  # noqa: E402

from bordanalizer.janela import Janela  # noqa: E402
from bordanalizer.sessao import Sessao  # noqa: E402

IMG = os.path.join(RAIZ, "docs", "img")
SNIFFER = os.path.join(RAIZ, "testes", "Sniffer-CAN.kicad_pcb")
QUATRO = sys.argv[1] if len(sys.argv) > 1 else os.path.join(RAIZ, "testes", "quatro_camadas.kicad_pcb")
app = QApplication(["prints", "--no-sandbox"])
j = None
PRONTA = "!!(window.bord&&bord.R&&document.querySelector('#espera').hidden)"
# posição na janela de um ponto da placa (x, y em mm, na camada dita) e clique de verdade nesse ponto
PONTO = "(function(x,y,cam){const p=bord.palco,c=p.dados.centro,k=p.camadas.findIndex(q=>q.nome===cam);const v=p.cam.position.clone().set(x-c[0],y-c[1],p.zDe(k)+p.grupo.position.z);v.project(p.cam);const b=p.tela.getBoundingClientRect();return [b.left+(v.x+1)/2*b.width,b.top+(1-v.y)/2*b.height]})"
CLIQUE = "(function(X,Y){const t=document.elementFromPoint(X,Y);for(const n of ['pointerdown','pointerup'])t.dispatchEvent(new PointerEvent(n,{clientX:X,clientY:Y,button:0,bubbles:true,pointerId:1}));return t.id})"


def esp(s):
    q = QEventLoop()
    QTimer.singleShot(int(s * 1000), q.quit)
    q.exec()


def js(codigo):
    q, r = QEventLoop(), []
    j.pagina.runJavaScript(codigo, 0, lambda v: (r.append(v), q.quit()))
    QTimer.singleShot(60000, q.quit)
    q.exec()
    return r[0] if r else None


def ate(condicao, limite=180):
    fim = time.time() + limite
    while time.time() < fim:
        if js(condicao):
            return
        esp(.3)
    raise SystemExit("não chegou: " + condicao)


def abre(placa, idioma="pt", w=1600, h=900, espera=5):
    global j
    if j:
        j.close()
        esp(.5)
    pasta = tempfile.mkdtemp()
    Sessao(pasta).opcoes(idioma=idioma)
    j = Janela(placa, pasta=pasta)
    j.resize(w, h)
    j.show()
    if placa:
        ate(PRONTA)
    else:
        ate("!!window.bord")
    esp(espera)


def foto(nome):
    esp(.8)
    j.vista.grab().toImage().save(os.path.join(IMG, nome + ".png"))
    print("imagem", nome, flush=True)


def confere(condicao, texto):
    print("[ok]   " if condicao else "[FALHA]", texto, flush=True)
    if not condicao:
        confere.falhas += 1


confere.falhas = 0


def sel():
    return json.loads(js("JSON.stringify(bord.sel)") or "null")


def clicar_na_placa(x, y, camada):
    X, Y = json.loads(js(f"JSON.stringify({PONTO}({x},{y},'{camada}'))"))
    onde = js(f"{CLIQUE}({X},{Y})")
    esp(1.2)
    return onde


def separar(pct):
    js(f"document.querySelector('#c-sep').value={pct};document.querySelector('#c-sep').oninput()")


os.makedirs(IMG, exist_ok=True)

# ---------- tela inicial ----------
abre("", espera=2)
foto("01-inicio")

# ---------- placa de duas camadas com esquema ----------
abre(SNIFFER)
P = j.sessao.placa
confere(js("!!bord.esq.d") and js("!document.querySelector('#trabalho').classList.contains('sem-esquema')"), "esquema carregado junto com a placa")
confere(js("bord.palco.camadas.length") == 2, "duas camadas de cobre no 3D")
foto("02-aberta")

js("bord.selPeca('U2','esquema')")
esp(2.5)
confere(sel() == dict(tipo="peca", ref="U2") and js("document.querySelectorAll('#d-corpo tr.pino').length") == 8, "componente escolhido no esquema mostra os 8 pinos nos dados")
confere(js("JSON.stringify(bord.palco.ultimo.pecas)") == '["U2"]' and js("bord.esq.sel.pecas.has('U2')"), "o mesmo componente fica aceso na placa e no esquema")
foto("03-componente")

js("document.querySelectorAll('#d-corpo tr.pino')[0].click()")
esp(2)
confere(js("JSON.stringify(bord.esq.sel.pino)") == '["U2","1"]' and js("bord.palco.ultimo.pino.length") == 3, "pino escolhido nos dados é marcado nos dois lados")
foto("04-pino")

js("document.querySelector('#d-corpo tr.pino .link').click()")
esp(2)
confere(sel() == dict(tipo="rede", ref="/CAN_TX"), "o nome da rede na linha do pino abre a rede")
confere(js("document.querySelectorAll('#d-corpo .vai button').length") == 2, "a rede lista os dois componentes ligados")
js("document.querySelector('#d-corpo .volta').click()")
esp(1.5)
confere(sel() == dict(tipo="peca", ref="U2"), "o botão de voltar retorna ao componente")

# clique de verdade em trilhas da placa, de cima e de baixo
js("bord.limpar();bord.palco.opcao('pecas',false);bord.palco.vista('cima',true)")
esp(1)
certos = total = 0
for cam, vista in (("F.Cu", "cima"), ("B.Cu", "baixo")):
    js(f"bord.palco.vista('{vista}',true)")
    esp(1)
    for t in [t for t in P.trilhas if t.camada == cam and abs(t.x2 - t.x1) + abs(t.y2 - t.y1) > 1.5][:8]:
        onde = clicar_na_placa((t.x1 + t.x2) / 2, (t.y1 + t.y2) / 2, cam)
        total += 1
        if onde == "tela":
            certos += (sel() or {}).get("ref") == t.rede
        else:
            total -= 1          # o ponto ficou atrás de um painel: não conta
confere(total >= 10 and certos == total, f"clique em {total} trilhas da placa abriu a rede certa em {certos}")
confere("mm" in (js("document.querySelector('.clicado')?.textContent") or ""), "o ponto clicado diz o que há ali e em que camada")
js("bord.palco.opcao('pecas',true);bord.palco.vista('3d',true)")

js("bord.selRede('+3.3V','busca')")
esp(2.5)
confere(js("bord.esq.sel.redes.has('+3.3V')") and js("bord.palco.gRealce.children.length") >= 2, "rede escolhida acende no esquema e nas camadas da placa")
foto("05-rede")

# busca
js("{const i=document.querySelector('#b-texto');i.focus();i.value='can';i.oninput()}")
esp(.8)
confere(js("document.querySelectorAll('#achados [role=option]').length") >= 3, "a busca lista componentes e redes")
foto("06-busca")
js("{const i=document.querySelector('#b-texto');i.value='';i.oninput();i.blur()};bord.limpar()")

# painéis: arrastar, recolher, fechar e lembrar
js("(function(){const t=document.querySelector('#hud-camadas .h-topo'),b=t.getBoundingClientRect(),e=(n,x,y)=>t.dispatchEvent(new PointerEvent(n,{clientX:x,clientY:y,button:0,bubbles:true,pointerId:7}));e('pointerdown',b.left+40,b.top+15);e('pointermove',b.left+40,b.top+215);e('pointerup',b.left+40,b.top+215)})()")
esp(.8)
confere(abs(js("document.querySelector('#hud-camadas').offsetTop") - 212) < 3, "o painel de camadas vai para onde é arrastado")
confere(Sessao(j.sessao.pasta).opcoes()["paineis"]["camadas"]["y"] > 0, "o lugar do painel fica guardado")
js("document.querySelector('#hud-camadas .h-rec').click()")
esp(.5)
confere(js("document.querySelector('#hud-camadas').offsetHeight") < 60, "o painel recolhe para a barra de título")
js("document.querySelector('#hud-camadas .h-rec').click();document.querySelector('#hud-dados .h-fec').click()")
esp(.5)
confere(js("document.querySelector('#hud-dados').hidden") and js("document.querySelector('#b-dados').getAttribute('aria-pressed')") == "false", "o painel de dados fecha e o botão de cima mostra isso")
js("bord.selPeca('U5','busca')")
esp(2)
confere(not js("document.querySelector('#hud-dados').hidden"), "escolher um item reabre o painel de dados")
js("bord.configurar()")
esp(.8)
foto("07-configuracoes")
js("bord.fechar();bord.limpar()")

# ---------- placa de quatro camadas ----------
abre(QUATRO, espera=8)
P = j.sessao.placa
n = len(P.cobres)
confere(js("bord.palco.camadas.length") == n and n >= 4, f"{n} camadas de cobre no 3D, com as de dentro")
tem_esquema = js("!!bord.esq.d")
foto("10-quatro-camadas")
separar(60)
js("bord.palco.vista('3d',true)")
esp(2)
z = json.loads(js("JSON.stringify(bord.palco.camadas.map((k,i)=>bord.palco.zDe(i)))"))
confere(all(a - b > 1 for a, b in zip(z, z[1:])), "separar as camadas afasta cada uma da seguinte")
foto("11-separadas")
js("document.querySelector('#v-cores').click()")
esp(1.5)
foto("12-uma-cor-por-camada")
js("document.querySelector('#v-cores').click()")
# isolar a primeira camada de dentro e clicar no cobre dela
separar(0)
js("document.querySelectorAll('#c-lista .cam button')[1].click();bord.palco.vista('cima',true)")
esp(1.5)
confere(js("JSON.stringify(bord.palco.camadas.map(k=>k.ver))") == json.dumps([i == 1 for i in range(n)]).replace(" ", ""), "isolar mostra só a camada escolhida")
interna = P.cobres[1].nome
rede, area = max(((r, a) for (c, r), a in j.sessao.geo.cobre.items() if c == interna and not a.is_empty), key=lambda k: k[1].area)
pt = area.representative_point()
onde = clicar_na_placa(pt.x, pt.y, interna)
confere(onde == "tela" and sel() == dict(tipo="rede", ref=rede), f"clique no cobre da camada interna {interna} abriu a rede {rede}")
confere(interna in (js("document.querySelector('.clicado')?.textContent") or ""), "os dados dizem em que camada foi o clique")
foto("13-camada-interna")
js("document.querySelector('#c-todas').click()")
esp(.5)
confere(js("bord.palco.camadas.every(k=>k.ver)"), "Mostrar todas devolve as camadas")
# cobre nu, sem máscara e sem substrato, com uma rede acesa em todas as camadas
separar(70)
js("document.querySelector('#v-mascara').click();document.querySelector('#v-pecas').click();bord.palco.vista('3d',true)")
esp(2)
foto("14-cobre-nu")
js("document.querySelector('#v-mascara').click();document.querySelector('#v-pecas').click()")
separar(0)

# ---------- outros idiomas ----------
for lingua in ("en", "de"):
    abre(SNIFFER, idioma=lingua)
    js("bord.selRede('+3.3V','busca')")
    esp(2.5)
    confere(js("document.querySelector('#hud-camadas h3').textContent") == dict(en="Layers", de="Lagen")[lingua], f"tela em {lingua}")
    confere(not js("[...document.querySelectorAll('#topo button, .hud h3, .hud label, .d-sec')].some(e=>/[ãçõáéíóú]/i.test(e.textContent))"), f"sem texto em português na tela em {lingua}")
    foto(f"20-{lingua}")

j.close()
print("TUDO CERTO" if not confere.falhas else f"{confere.falhas} FALHA(S)")
sys.exit(1 if confere.falhas else 0)
