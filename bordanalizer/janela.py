"""Janela do programa e a ponte com a tela. A ponte só oferece leitura da placa e do esquema."""
from __future__ import annotations

import base64
import json
import os
import sys
import tempfile
import traceback

from PySide6.QtCore import QObject, QProcess, QRunnable, Qt, QThreadPool, QTimer, QUrl, Signal, Slot
from PySide6.QtGui import QIcon
from PySide6.QtWebChannel import QWebChannel
from PySide6.QtWebEngineCore import QWebEnginePage, QWebEngineSettings
from PySide6.QtWebEngineWidgets import QWebEngineView
from PySide6.QtWidgets import QApplication, QFileDialog, QMainWindow

from . import NOME, VERSAO, esquema, idioma
from .abrir import FILTRO
from .cena import montar
from .idioma import T
from .ipc2581 import ErroDeLeitura
from .modelos import Modelos
from .sessao import PAINEIS, Sessao

WEB = os.path.join(os.path.dirname(os.path.abspath(__file__)), "web")
ERROS = (ErroDeLeitura,)
CORES = ("azul", "verde", "preta", "vermelha", "branca")


class _Tarefa(QRunnable):
    def __init__(self, f):
        super().__init__()
        self.f = f

    def run(self):
        self.f()


class Ponte(QObject):
    resposta = Signal(int, bool, str)
    soltaram = Signal(str)
    mudou = Signal(str)
    esquema_mudou = Signal()
    andamento = Signal(str)

    def __init__(self, janela, sessao, abrir=""):
        super().__init__(janela)
        self.janela, self.s, self.primeiro = janela, sessao, abrir
        self.fila = QThreadPool(self)
        self.pasta = tempfile.TemporaryDirectory(prefix="bordanalizer-cena-", ignore_cleanup_errors=True)
        self.fila.setMaxThreadCount(5)
        # olha se a placa foi salva de novo no KiCad
        self._visto = self._novo = self._visto_e = self._novo_e = None
        self.relogio = QTimer(self)
        self.relogio.timeout.connect(self._olhar)
        self.relogio.start(1500)

    def _marca(self):
        try:
            e = os.stat(self.s.placa.caminho)
            return self.s.placa.caminho, e.st_mtime_ns, e.st_size
        except (OSError, AttributeError):
            return None

    def _olhar_esquema(self):
        m = []
        for a in self.s._arqs_esquema:
            try:
                e = os.stat(a)
                m.append((a, e.st_mtime_ns, e.st_size))
            except OSError:
                return              # no meio da gravação
        if not m or not self._visto_e or [x[0] for x in m] != [x[0] for x in self._visto_e]:
            self._visto_e, self._novo_e = m, None
        elif m == self._visto_e:
            self._novo_e = None
        elif m == self._novo_e:
            self._visto_e, self._novo_e = m, None
            self.esquema_mudou.emit()
        else:
            self._novo_e = m

    def _olhar(self):
        self._olhar_esquema()
        m = self._marca()
        if not m or m == self._visto:
            self._novo = None
        elif not self._visto or self._visto[0] != m[0]:
            self._visto = m
        elif m == self._novo:       # parou de mudar: o KiCad terminou de salvar
            self._visto, self._novo = m, None
            self.mudou.emit(m[0])
        else:
            self._novo = m

    @Slot(int, str, str)
    def pedir(self, id_, metodo, args):
        f = getattr(self, "_m_" + metodo, None)
        if f is None:
            self.resposta.emit(id_, False, "Pedido desconhecido.")
            return
        self._responder(id_, lambda: f(**json.loads(args)))

    def _responder(self, id_, f):
        try:
            r = f()
            if isinstance(r, _Demorado):
                self.fila.start(_Tarefa(lambda: self._responder(id_, r.f)))
                return
            self.resposta.emit(id_, True, json.dumps(r, ensure_ascii=False))
        except ERROS as e:
            self.resposta.emit(id_, False, str(e))
        except Exception:  # a tela precisa saber que falhou, em vez de esperar para sempre
            traceback.print_exc()
            self.resposta.emit(id_, False, T("Ocorreu um erro interno. O arquivo da placa não foi alterado."))

    # ---------- pedidos da tela ----------
    def _m_inicio(self):
        r = dict(recentes=self._m_recentes()["recentes"], abrir=self.primeiro, opcoes=self.s.opcoes(), catalogo=idioma.catalogo(), versao=VERSAO)
        self.primeiro = ""
        return r

    def _m_recentes(self):
        return dict(recentes=[dict(caminho=c, nome=os.path.basename(c)) for c in self.s.recentes()])

    def _m_idioma(self, idioma_):
        idioma.escolher(idioma_)
        self.janela.setWindowTitle(NOME)
        return dict(opcoes=self.s.opcoes(idioma=idioma.atual()), catalogo=idioma.catalogo())

    def _m_escala(self, valor):
        v = min(max(float(valor), 0.6), 2.0)
        self.janela.vista.setZoomFactor(v)
        return self.s.opcoes(escala=v)

    def _m_video(self, modo):
        return self.s.opcoes(video=modo if modo in VIDEOS else VIDEOS[0], video_escolhido=True, video_falhas=0)

    def _m_guardar(self, esquema=None, divisoria=None, cor=None, paineis=None):
        """Como a pessoa deixou a tela, para a próxima abertura."""
        m = {}
        if esquema is not None:
            m["esquema"] = bool(esquema)
        if divisoria is not None:
            m["divisoria"] = min(max(float(divisoria), 0.2), 0.8)
        if cor in CORES:
            m["cor"] = cor
        if isinstance(paineis, dict):
            m["paineis"] = {**self.s.opcoes()["paineis"], **{k: v for k, v in paineis.items() if k in PAINEIS and isinstance(v, dict)}}
        self.s.opcoes(**m)
        return {}

    def _m_registrar(self, texto):
        print(f"[vídeo] modo {self.janela.modo}; {str(texto)[:300]}", file=sys.stderr)
        self.janela.conferir_video()
        return {}

    def _m_abrir(self, caminho=""):
        if not caminho:
            caminho, _ = QFileDialog.getOpenFileName(self.janela, T("Abrir placa"), "", FILTRO.replace("Placas (", T("Placas") + " (").replace("Todos (", T("Todos") + " ("))
            if not caminho:
                return dict(cancelado=True)

        def ler():
            self.s.abrir(caminho, self.andamento.emit)
            self.andamento.emit(T("Preparando o 3D…"))
            # em placa grande a cena tem muitos MB: por arquivo é bem mais rápido que pela ponte
            arq = os.path.join(self.pasta.name, "cena.json")
            with open(arq, "w", encoding="utf-8") as f:
                json.dump(montar(self.s.placa, self.s.geo), f, separators=(",", ":"))
            return dict(resumo=self.s.resumo(), cena=QUrl.fromLocalFile(arq).toString())
        return _Demorado(ler)

    def _m_esquema(self, escolher=False):
        """Desenho do esquema, por arquivo como a cena. Sem esquema ao lado da placa, `url` vem vazia."""
        caminho = ""
        if escolher:
            caminho, _ = QFileDialog.getOpenFileName(self.janela, T("Abrir esquema"), os.path.dirname(self.s.placa.caminho), esquema.FILTRO.replace("Esquemas (", T("Esquemas") + " (").replace("Todos (", T("Todos") + " ("))
            if not caminho:
                return dict(cancelado=True)

        def ler():
            d = self.s.esquema(caminho)
            if not d:
                return dict(url="")
            arq = os.path.join(self.pasta.name, "esquema.json")
            with open(arq, "w", encoding="utf-8") as f:
                json.dump(d, f, ensure_ascii=False, separators=(",", ":"))
            return dict(url=QUrl.fromLocalFile(arq).toString())
        return _Demorado(ler)

    def _m_pecas_3d(self):
        def fazer():
            self.modelos = Modelos(self.s.pasta, self.pasta.name)
            return self.modelos.preparar(self.s.placa)
        return _Demorado(fazer)

    def _m_guardar_peca_3d(self, chave, dado):
        try:
            self.modelos.guardar(chave, base64.b64decode(dado))
        except OSError:
            pass            # sem espaço ou sem permissão: só converte de novo da próxima vez
        return {}

    def _m_peca(self, ref):
        return self.s.peca(ref)

    def _m_rede(self, rede, x=None, y=None, camada=None):
        return self.s.rede(rede, x, y, camada)


class _Demorado:
    """Marca um pedido que deve rodar fora da linha da janela."""

    def __init__(self, f):
        self.f = f


class _Pagina(QWebEnginePage):
    def acceptNavigationRequest(self, url, tipo, principal):
        return url.isLocalFile() and url.toLocalFile().startswith(WEB.replace("\\", "/"))

    def javaScriptConsoleMessage(self, nivel, texto, linha, fonte):
        print(f"[tela] {texto} ({os.path.basename(fonte)}:{linha})", file=sys.stderr)


class _Vista(QWebEngineView):
    solto = Signal(str)

    def __init__(self):
        super().__init__()
        self.setAcceptDrops(True)

    @staticmethod
    def _arquivo(e):
        us = e.mimeData().urls()
        return us[0].toLocalFile() if us and us[0].isLocalFile() else ""

    def dragEnterEvent(self, e):
        if self._arquivo(e):
            e.acceptProposedAction()

    def dragMoveEvent(self, e):
        e.acceptProposedAction()

    def dropEvent(self, e):
        c = self._arquivo(e)
        if c:
            e.acceptProposedAction()
            self.solto.emit(c)


class Janela(QMainWindow):
    def __init__(self, abrir="", pasta=None, modo="direto"):
        super().__init__()
        self.modo, self.reabrir = modo, False
        self.setWindowTitle(NOME)
        icone = os.path.join(WEB, "icone.ico")
        if os.path.exists(icone):
            self.setWindowIcon(QIcon(icone))
        self.resize(1500, 900)
        self.setMinimumSize(980, 620)
        self.vista = _Vista()
        self.pagina = _Pagina(self.vista)
        self.vista.setPage(self.pagina)
        self.vista.setContextMenuPolicy(Qt.ContextMenuPolicy.NoContextMenu)
        cfg = self.pagina.settings()
        cfg.setAttribute(QWebEngineSettings.WebAttribute.LocalContentCanAccessRemoteUrls, False)
        cfg.setAttribute(QWebEngineSettings.WebAttribute.LocalContentCanAccessFileUrls, True)
        cfg.setAttribute(QWebEngineSettings.WebAttribute.WebGLEnabled, True)
        self.sessao = Sessao(pasta)
        op = self.sessao.opcoes()
        idioma.escolher(op["idioma"])
        self.vista.setZoomFactor(op["escala"])
        # ao carregar a página, o Chromium volta para 100 %
        self.pagina.loadFinished.connect(lambda _: self.vista.setZoomFactor(self.sessao.opcoes()["escala"]))
        self.ponte = Ponte(self, self.sessao, abrir)
        self.vista.solto.connect(self.ponte.soltaram)
        self.canal = QWebChannel(self.pagina)
        self.canal.registerObject("ponte", self.ponte)
        self.pagina.setWebChannel(self.canal)
        self.pagina.setBackgroundColor(Qt.GlobalColor.black)
        self.vista.load(QUrl.fromLocalFile(os.path.join(WEB, "index.html")))
        self.setCentralWidget(self.vista)

    def conferir_video(self, vez=1):
        """Com OpenGL no Windows, confere se a página chegou à janela. Se não chegou, reabre com Direct3D."""
        if sys.platform != "win32" or self.modo != "opengl":
            return
        QTimer.singleShot(1500, lambda: self._conferir_video(vez))

    def _conferir_video(self, vez):
        if self.vista.page() is not self.pagina:
            return
        if self.isMinimized() or not self.isVisible():
            self.conferir_video(vez)
        elif not _vazia(self.vista.grab().toImage()):
            _confirmar_video(self.sessao)
            self.sessao.opcoes(video_falhas=0)
        elif vez < 3:
            self.conferir_video(vez + 1)
        else:
            print("[vídeo] a janela ficou sem imagem com OpenGL; reabrindo com Direct3D", file=sys.stderr)
            self.sessao.opcoes(video="direto", video_escolhido=True)
            self.reabrir = True
            self.close()

    def closeEvent(self, e):
        _confirmar_video(self.sessao)
        # a página precisa sair antes do perfil, senão o Qt reclama ao fechar
        self.vista.setPage(None)
        self.ponte.relogio.stop()
        self.ponte.pasta.cleanup()
        self.sessao.tmp.cleanup()
        self.pagina.deleteLater()
        super().closeEvent(e)


VIDEOS = ("opengl", "direto")
MARCA = "video-em-teste"         # existe só entre a abertura e a confirmação de que a janela mostrou imagem


def _preparar_video(modo, sessao):
    """No Windows com Direct3D, o Qt WebEngine pode exibir o quadro antes de a GPU terminar, e a imagem sai em pedaços
    (QTBUG-123181, QTBUG-129721, QTBUG-137509; mais comum com NVIDIA). Com OpenGL, a troca de imagem entre o Chromium
    e a janela usa WGL_NV_DX_interop, que espera o quadro terminar.

    Não usar --disable-gpu-compositing: sem janela própria, o Chromium pinta na área de trabalho, no canto 0,0,
    e fica uma cópia parada do programa por cima de tudo (versões 0.7.1 e 0.7.2).

    Se a abertura anterior com OpenGL não chegou a mostrar imagem, esta usa Direct3D. Só na segunda falha seguida a troca é
    definitiva: um programa encerrado durante a abertura também deixa a marca.
    """
    modo = modo if modo in VIDEOS else VIDEOS[0]
    if sys.platform != "win32":
        return modo
    marca = os.path.join(sessao.pasta, MARCA)
    if modo == "opengl" and os.path.exists(marca):
        print("[vídeo] a abertura anterior com OpenGL falhou; usando Direct3D", file=sys.stderr)
        modo, n = "direto", sessao.opcoes()["video_falhas"] + 1
        sessao.opcoes(video_falhas=n)
        if n >= 2:                  # duas seguidas: o computador não aceita OpenGL
            sessao.opcoes(video="direto", video_escolhido=True)
        _confirmar_video(sessao)
    if modo == "opengl":
        os.environ["QSG_RHI_BACKEND"] = "opengl"
        try:
            os.makedirs(sessao.pasta, exist_ok=True)
            with open(marca, "w"):
                pass
        except OSError:
            pass
    return modo


def _confirmar_video(sessao):
    try:
        os.remove(os.path.join(sessao.pasta, MARCA))
    except OSError:
        pass


def _vazia(imagem):
    """Janela inteira de uma cor só: a página está pronta, mas a imagem não chegou."""
    if imagem.isNull():
        return True
    m = imagem.scaled(160, 100)
    return len({m.pixel(x, y) for x in range(0, 160, 2) for y in range(0, 100, 2)}) < 3


def executar(argv):
    sessao = Sessao()
    modo = _preparar_video(sessao.opcoes()["video"], sessao)
    app = QApplication(argv[:1])
    app.setApplicationName(NOME)
    alvo = next((a for a in argv[1:] if not a.startswith("-") and os.path.exists(a)), "")
    j = Janela(os.path.abspath(alvo) if alvo else "", modo=modo)
    j.show()
    r = app.exec()
    if j.reabrir:
        QProcess.startDetached(sys.executable, [os.path.abspath(argv[0]), *argv[1:]])
    return r


__all__ = ["executar", "Janela"]
