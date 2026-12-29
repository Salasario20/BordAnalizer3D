"""A placa aberta, o esquema e o que os painéis pedem. Não depende da janela. Nada aqui grava no projeto."""
from __future__ import annotations

import json
import os
import sys
import tempfile
import threading

from . import dados, esquema, idioma
from .abrir import abrir_placa
from .geometria import Geo
from .idioma import T
from .ipc2581 import ErroDeLeitura
from .pecas import Catalogo

# cada painel flutuante: posição em fração do espaço livre da área de trabalho (-1 = lugar de fábrica), aberto ou fechado, inteiro ou recolhido
PAINEIS = {"dados": dict(x=-1.0, y=-1.0, aberto=True, recolhido=False), "camadas": dict(x=-1.0, y=-1.0, aberto=True, recolhido=False)}


def pasta_dados():
    if sys.platform == "win32":
        base = os.environ.get("APPDATA") or os.path.expanduser("~")
    else:
        base = os.environ.get("XDG_CONFIG_HOME") or os.path.expanduser("~/.config")
    return os.path.join(base, "BordAnalizer3D")


class Sessao:
    def __init__(self, pasta=None):
        self.pasta = pasta or pasta_dados()
        self.tmp = tempfile.TemporaryDirectory(prefix="bordanalizer-", ignore_cleanup_errors=True)
        self.trava = threading.RLock()
        self.placa = self.geo = self.cat = None
        self._arqs_esquema, self._nomes_esquema = [], {}

    # ---------- placa ----------
    def abrir(self, caminho, avisar=lambda t: None):
        caminho = os.path.abspath(os.fspath(caminho))
        avisar(T("Lendo o arquivo…"))
        placa = abrir_placa(caminho, self.tmp.name, avisar)
        avisar(T("Juntando o cobre de {0} redes…", len(placa.redes)))
        geo = Geo(placa)
        geo.cobre       # noqa: B018 - calcula aqui, fora da linha da janela
        with self.trava:
            self.placa, self.geo, self.cat = placa, geo, Catalogo(placa)
            self._arqs_esquema, self._nomes_esquema = [], {}
        self._recente(caminho)

    def resumo(self):
        p = self.placa
        xs, ys = [a for a, _ in p.contorno], [b for _, b in p.contorno]
        pecas = sorted(((r, q.valor) for r, q in p.pecas.items() if q.pinos or q.valor), key=lambda k: dados.ordem(k[0]))
        return dict(nome=p.nome, caminho=p.caminho, largura=round(max(xs) - min(xs), 2), altura=round(max(ys) - min(ys), 2), espessura=round(p.espessura, 3),
                    camadas=[c.nome for c in p.cobres], pecas=pecas, redes=p.redes, avisos=[str(a) for a in p.avisos])

    def peca(self, ref):
        with self.trava:
            if ref not in self.placa.pecas:
                raise ErroDeLeitura(T("O componente {0} não está nesta placa.", ref))
            return dados.componente(self.placa, self.cat, ref, self._nomes_esquema.get(ref))

    def rede(self, rede, x=None, y=None, camada=None):
        with self.trava:
            d = dados.rede(self.placa, self.cat, rede, x, y, camada)
            for l in d["ligacoes"]:         # o nome do pino pode estar só no esquema
                extra = self._nomes_esquema.get(l["ref"], {})
                for q in l["pinos"]:
                    q["nome"] = q["nome"] or extra.get(q["n"], "")
            return d

    # ---------- esquema ----------
    def _guardados(self):
        try:
            with open(os.path.join(self.pasta, "esquemas.json"), encoding="utf-8") as f:
                d = json.load(f)
            return d if isinstance(d, dict) else {}
        except (OSError, ValueError):
            return {}

    def esquema(self, caminho=""):
        """Esquema da placa aberta, já cruzado com ela. None quando não há arquivo. O caminho escolhido à mão fica guardado."""
        with self.trava:
            placa = self.placa
        guardado = self._guardados().get(placa.caminho, "")
        arq = caminho or (guardado if os.path.isfile(guardado) else "") or esquema.achar(placa.local or placa.caminho)
        if not arq:
            self._arqs_esquema = []
            return None
        e = esquema.ler_esquema(arq, placa)
        d = e.montar(placa)
        if d["estranho"] and (caminho or not guardado):
            mesmo_nome = os.path.splitext(os.path.basename(arq))[0].lower() == os.path.splitext(os.path.basename(placa.local or placa.caminho))[0].lower()
            if not caminho and not mesmo_nome:        # esquema de outro projeto que estava na mesma pasta
                self._arqs_esquema = []
                return None
            raise ErroDeLeitura(T("O esquema {0} não corresponde a esta placa.", os.path.basename(arq)))
        with self.trava:
            if self.placa is not placa:
                raise ErroDeLeitura(T("A placa foi trocada durante a leitura do esquema."))
            self._arqs_esquema, self._nomes_esquema = e.arquivos, d.pop("nomes_pinos")
            if caminho:
                g = self._guardados()
                g[placa.caminho] = os.path.abspath(caminho)
                try:
                    self._gravar(os.path.join(self.pasta, "esquemas.json"), dict(list(g.items())[-200:]))
                except OSError:
                    pass
        return d

    # ---------- o que fica guardado ----------
    @staticmethod
    def _gravar(arquivo, obj):
        os.makedirs(os.path.dirname(arquivo), exist_ok=True)
        tmp = arquivo + ".tmp"
        with open(tmp, "w", encoding="utf-8") as f:
            json.dump(obj, f, ensure_ascii=False, indent=1)
        os.replace(tmp, arquivo)

    def opcoes(self, **mudar):
        """O que vale para todas as placas: idioma, escala, vídeo e como a pessoa deixou a tela."""
        arq = os.path.join(self.pasta, "opcoes.json")
        op = dict(video="opengl", video_escolhido=False, video_falhas=0, idioma="", escala=1.0, esquema=True, divisoria=0.45, cor="azul", paineis={})
        try:
            with open(arq, encoding="utf-8") as f:
                op.update({k: v for k, v in json.load(f).items() if k in op and type(v) is type(op[k])})
            op["escala"] = min(max(op["escala"], 0.6), 2.0)
        except (OSError, ValueError, AttributeError):
            pass
        if op["idioma"] not in idioma.IDIOMAS:
            op["idioma"] = idioma.do_sistema()
        if op["video"] not in ("opengl", "direto") or op["video"] == "direto" and not op["video_escolhido"]:
            op["video"] = "opengl"
        if mudar:
            op.update({k: v for k, v in mudar.items() if k in op and type(v) is type(op[k])})
            try:
                self._gravar(arq, op)
            except OSError:
                pass
        # painel que nunca foi mexido, ou guardado com defeito, fica no lugar de fábrica
        limpo = {}
        for nome, padrao in PAINEIS.items():
            g = op["paineis"].get(nome) if isinstance(op["paineis"].get(nome), dict) else {}
            limpo[nome] = {k: (g[k] if type(g.get(k)) in ((int, float) if isinstance(v, float) else (type(v),)) else v) for k, v in padrao.items()}
            for k in ("w", "h"):
                if isinstance(g.get(k), (int, float)) and 120 <= g[k] <= 4000:
                    limpo[nome][k] = g[k]
        op["paineis"] = limpo
        return op

    def recentes(self):
        try:
            with open(os.path.join(self.pasta, "recentes.json"), encoding="utf-8") as f:
                return [c for c in json.load(f) if isinstance(c, str) and os.path.exists(c)][:6]
        except (OSError, ValueError, TypeError):
            return []

    def _recente(self, caminho):
        try:
            self._gravar(os.path.join(self.pasta, "recentes.json"), [caminho] + [c for c in self.recentes() if c != caminho][:5])
        except OSError:
            pass


__all__ = ["Sessao", "pasta_dados", "ErroDeLeitura"]
