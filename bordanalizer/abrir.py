"""Porta de entrada: descobre o tipo do arquivo e chama o leitor certo.

Lê direto: KiCad (.kicad_pcb), Altium (.PcbDoc), Eagle e Fusion (.brd), ODB++ e IPC-2581.
Se a pessoa tem o KiCad 10, ele converte o resto (Allegro, PADS, P-CAD, CADSTAR) numa cópia temporária.
Gerber não entra: não traz o nome das peças nem das redes.
"""
from __future__ import annotations

import glob
import os
import re
import shutil
import subprocess
import sys
import tempfile
import traceback
import zipfile

from .idioma import T
from .altium import ler_altium
from .eagle import ler_eagle
from .ipc2581 import ErroDeLeitura, ler
from .kicad_pcb import ler_kicad
from .malhas import dar_rede
from .odb import eh_odb, ler_odb

ALTIUM = (".pcbdoc", ".cspcbdoc", ".cmpcbdoc", ".swpcbdoc")
ESQUEMA = (".kicad_sch", ".schdoc", ".prjpcb", ".sch")
GERBER = (".gbr", ".ger", ".gtl", ".gbl", ".gto", ".gbo", ".gts", ".gbs", ".drl", ".xln", ".gko", ".gm1")
SEM_JANELA = {"creationflags": 0x08000000} if sys.platform == "win32" else {}
OUTROS = (".asc", ".pcb", ".cpa", ".fab")
FILTRO = ("Placas (*.kicad_pcb *.PcbDoc *.CSPcbDoc *.CMPcbDoc *.SWPcbDoc *.brd *.tgz *.tar *.gz *.zip *.xml *.cvg *.asc *.pcb *.cpa *.PrjPcb *.kicad_pro);;"
          "KiCad (*.kicad_pcb *.kicad_pro);;Altium (*.PcbDoc *.PrjPcb *.CSPcbDoc *.CMPcbDoc *.SWPcbDoc);;Eagle e Fusion (*.brd);;ODB++ (*.tgz *.tar *.gz *.zip);;IPC-2581 (*.xml *.cvg);;Todos (*)")
DE_GERBER = "O Gerber contém só o desenho do cobre: não informa componentes nem redes, e sem isso não é possível ligar a placa ao esquema. Abra o arquivo da placa ou exporte em ODB++ ou IPC-2581."


def _comeco(caminho, n=6000):
    try:
        with open(caminho, "rb") as f:
            return f.read(n)
    except OSError as e:
        raise ErroDeLeitura(T("Não foi possível abrir {0} ({1}).", os.path.basename(caminho), e.strerror)) from None


def _do_projeto(caminho):
    """Do arquivo de projeto ou do esquema para a placa ao lado."""
    pasta, nome = os.path.split(caminho)
    base, ext = os.path.splitext(nome)
    if ext.lower() == ".prjpcb":
        t = _comeco(caminho, 4_000_000).decode("utf-8", "replace")
        achadas = [os.path.join(pasta, m.strip().replace("\\", os.sep)) for m in re.findall(r"^DocumentPath=(.+?\.PcbDoc)\s*$", t, re.M | re.I)]
    else:
        fim = ".kicad_pcb" if "kicad" in ext.lower() else ".PcbDoc" if ext.lower() == ".schdoc" else ".brd"
        achadas = [os.path.join(pasta, base + fim)]
        if not os.path.isfile(achadas[0]):
            achadas = glob.glob(os.path.join(glob.escape(pasta), "*" + fim))
    achadas = [a for a in achadas if os.path.isfile(a)]
    if len(achadas) == 1:
        return achadas[0]
    if achadas:
        raise ErroDeLeitura(T("Este projeto tem mais de uma placa. Abra diretamente: ") + ", ".join(os.path.basename(a) for a in achadas[:6]) + ".")
    raise ErroDeLeitura(T("{0} não é o arquivo da placa, e o arquivo da placa não foi encontrado na mesma pasta.", nome))


def _do_zip(caminho, pasta):
    """Um .zip do projeto: tira a placa e o esquema que a acompanha, numa pasta temporária."""
    pasta = tempfile.mkdtemp(dir=pasta)
    with zipfile.ZipFile(caminho) as z:
        nomes = [i for i in z.infolist() if not i.is_dir() and "__macosx" not in i.filename.lower() and "-backups/" not in i.filename and not os.path.basename(i.filename).startswith("_autosave")]
        for exts in ((".kicad_pcb",), ALTIUM, (".brd",), (".xml", ".cvg")):
            q = [i for i in nomes if i.filename.lower().endswith(exts)]
            if not q:
                continue
            if len(q) > 1:
                raise ErroDeLeitura(T("Este .zip tem mais de uma placa. Extraia e abra a placa desejada: ") + ", ".join(os.path.basename(i.filename) for i in q[:6]) + ".")
            if q[0].file_size > 800 * 1024 * 1024:
                raise ErroDeLeitura(T("A placa dentro deste .zip excede o tamanho suportado."))
            alvo = os.path.join(pasta, re.sub(r"[^\w .()+-]", "_", os.path.basename(q[0].filename)))
            with z.open(q[0]) as a, open(alvo, "wb") as b:
                shutil.copyfileobj(a, b)
            # o esquema pode ter folhas em subpastas: mantém o lugar de cada uma em relação à placa
            raiz, soma = os.path.dirname(q[0].filename), 0
            for i in nomes:
                rel = os.path.normpath(os.path.relpath(i.filename, raiz or "."))
                if i.filename.lower().endswith(ESQUEMA) and not rel.startswith("..") and not os.path.isabs(rel) and ":" not in rel:
                    soma += i.file_size
                    if soma > 300 * 1024 * 1024:
                        break
                    onde = os.path.join(pasta, rel)
                    os.makedirs(os.path.dirname(onde), exist_ok=True)
                    with z.open(i) as a, open(onde, "wb") as b:
                        shutil.copyfileobj(a, b)
            return alvo
        if any(i.filename.lower().endswith(GERBER) for i in nomes):
            raise ErroDeLeitura(T(DE_GERBER))
    raise ErroDeLeitura(T("Nenhuma placa foi encontrada dentro deste .zip."))


# ---------- o que só o KiCad sabe converter ----------
def _kicad_cli():
    if sys.platform == "win32":
        achados = []
        for base in {os.environ.get("ProgramFiles"), os.environ.get("ProgramW6432"), os.path.join(os.environ.get("LOCALAPPDATA", ""), "Programs")}:
            if base:
                achados += glob.glob(os.path.join(glob.escape(base), "KiCad", "*", "bin", "kicad-cli.exe"))
        v = lambda p: [int(x) for x in re.findall(r"\d+", p.split("KiCad")[-1].split("bin")[0])] or [0]
        return max(achados, key=v) if achados else None
    return shutil.which("kicad-cli") or ("/Applications/KiCad/KiCad.app/Contents/MacOS/kicad-cli" if os.path.isfile("/Applications/KiCad/KiCad.app/Contents/MacOS/kicad-cli") else None)


def _pelo_kicad(caminho, pasta, programa, avisar):
    cli = _kicad_cli()
    pede = T("Para abrir placa do {0}, instale o KiCad 10, que é gratuito e faz a conversão, ou exporte em ODB++ ou IPC-2581 e abra esse arquivo.", programa)
    if not cli:
        raise ErroDeLeitura(pede)
    try:
        v = subprocess.run([cli, "version"], stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, timeout=60, **SEM_JANELA).stdout.decode("ascii", "ignore").strip()
    except (OSError, subprocess.TimeoutExpired):
        v = ""
    if re.match(r"\d+", v) and int(v.split(".")[0]) < 10:
        raise ErroDeLeitura(T("O KiCad instalado é o {0}, que não converte placa do {1}. Atualize para o KiCad 10, ou exporte em ODB++ ou IPC-2581 e abra esse arquivo.", v, programa))
    avisar(T("Convertendo a placa do {0} com o KiCad…", programa))
    # trabalha numa cópia: o arquivo da pessoa nunca é tocado
    with tempfile.TemporaryDirectory(dir=pasta) as d:
        copia, sai = os.path.join(d, "placa" + os.path.splitext(caminho)[1]), os.path.join(pasta, os.path.splitext(os.path.basename(caminho))[0] + ".kicad_pcb")
        shutil.copyfile(caminho, copia)
        try:
            with tempfile.TemporaryFile() as log:
                r = subprocess.run([cli, "pcb", "import", "--format", "auto", "-o", sai, copia], stdin=subprocess.DEVNULL, stdout=log, stderr=log, timeout=600, cwd=d, **SEM_JANELA)
                log.seek(0)
                texto = log.read(3000).decode("utf-8", "replace")
        except (OSError, subprocess.TimeoutExpired):
            raise ErroDeLeitura(T("O KiCad não converteu esta placa. {0}", pede)) from None
        if not os.path.isfile(sai) or os.path.getsize(sai) < 100:
            print(f"[kicad] código {r.returncode}: {texto}", file=sys.stderr)
            raise ErroDeLeitura(T("O KiCad instalado não converteu esta placa. {0}", pede))
    p = ler_kicad(sai)
    p.caminho, p.y_invertido = caminho, True
    p.avisos.insert(0, T("Placa do {0} convertida pelo KiCad. Confira se os planos de cobre estão preenchidos.", programa))
    return p


def abrir_placa(caminho, pasta, avisar=lambda t: None):
    """Qualquer formato conhecido -> Placa. `pasta` é temporária."""
    try:
        return _limpar(_abrir(caminho, pasta, avisar))
    except (ErroDeLeitura, MemoryError):
        raise
    except Exception:           # arquivo pela metade ou de versão desconhecida: cada formato quebra num lugar diferente
        traceback.print_exc()
        raise ErroDeLeitura(T("Não foi possível ler {0}. O arquivo pode estar incompleto ou ser de uma versão não suportada. Salve o arquivo novamente, ou exporte em ODB++ ou IPC-2581.", os.path.basename(caminho))) from None


def _abrir(caminho, pasta, avisar):
    nome, ext = os.path.basename(os.path.normpath(caminho)), os.path.splitext(caminho)[1].lower()
    if os.path.isdir(caminho):
        if eh_odb(caminho):
            return _com_rede(ler_odb(caminho))
        achadas = [a for e in ("*.kicad_pcb", "*.PcbDoc", "*.brd") for a in glob.glob(os.path.join(glob.escape(caminho), e)) if not os.path.basename(a).startswith("_autosave")]
        if len(achadas) == 1:
            return _abrir(achadas[0], pasta, avisar)
        raise ErroDeLeitura(T("A pasta {0} não é ODB++. Abra o arquivo da placa.", nome))
    if ext in (".kicad_pro", ".kicad_sch", ".prjpcb", ".schdoc", ".sch"):
        return _abrir(_do_projeto(caminho), pasta, avisar)
    ini = _comeco(caminho)
    if ini.lstrip()[:10] == b"(kicad_pcb" or ext == ".kicad_pcb":
        p = ler_kicad(caminho)
        p.y_invertido = True        # a posição mostrada tem de ser a mesma que o KiCad mostra
        return p
    if ini[:8] == b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1" or ext in ALTIUM:
        return ler_altium(caminho, pasta)
    if ini[:4] == b"PK\x03\x04":
        if eh_odb(caminho) and not _tem_placa(caminho):
            return _com_rede(ler_odb(caminho))
        p = _abrir(_do_zip(caminho, pasta), pasta, avisar)
        p.local, p.caminho = p.caminho, caminho
        return p
    if b"<eagle" in ini:
        return ler_eagle(caminho)
    if ini[:2] == b"\x1f\x8b" or ini[257:262] == b"ustar" or ext in (".tgz", ".tar"):
        if not eh_odb(caminho):
            raise ErroDeLeitura(T("{0} está corrompido ou não é ODB++.", nome))
        return _com_rede(ler_odb(caminho))
    if ext in GERBER or re.match(rb"\s*(G04|%FS|%MO|M48|%TF)", ini):
        raise ErroDeLeitura(T(DE_GERBER))
    if ext == ".brd":
        if b"\x10\x00" == ini[:2] or b"\x10\x80" == ini[:2]:
            raise ErroDeLeitura(T("{0} é de uma versão do Eagle anterior à 6. Abra no Eagle ou no Fusion, salve novamente e abra o arquivo salvo.", nome))
        if ini.startswith(b"PCBNEW"):
            raise ErroDeLeitura(T("{0} é de uma versão antiga do KiCad. Abra no KiCad atual, salve como .kicad_pcb e abra o arquivo salvo.", nome))
        return _pelo_kicad(caminho, pasta, "Allegro", avisar)
    if ini.lstrip()[:5] == b"!PADS" or ext == ".asc":
        return _pelo_kicad(caminho, pasta, "PADS", avisar)
    if ext in OUTROS:
        return _pelo_kicad(caminho, pasta, {".cpa": "CADSTAR", ".pcb": "P-CAD"}.get(ext, "Allegro"), avisar)
    return _com_rede(ler(caminho))


def _limpar(placa):
    """Plugue de cabo e anotação desenhados ao lado da placa não são peça dela."""
    if placa.contorno:
        xs, ys = [x for x, _ in placa.contorno], [y for _, y in placa.contorno]
        com_pad = {p.peca for p in placa.pads if p.peca}
        for r in [r for r, p in placa.pecas.items() if r not in com_pad and not (min(xs) - 2 <= p.x <= max(xs) + 2 and min(ys) - 2 <= p.y <= max(ys) + 2)]:
            del placa.pecas[r]
    return placa


def _com_rede(placa):
    placa.avisos += dar_rede(placa)
    return placa


def _tem_placa(caminho):
    with zipfile.ZipFile(caminho) as z:
        return any(n.lower().endswith((".kicad_pcb", *ALTIUM)) for n in z.namelist())
