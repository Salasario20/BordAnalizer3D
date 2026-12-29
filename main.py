import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))


def _registro():
    """Sem console (pythonw), as mensagens vão para um arquivo que dá para mandar quando algo falhar."""
    from bordanalizer.sessao import pasta_dados
    pasta = pasta_dados()
    os.makedirs(pasta, exist_ok=True)
    atual, antes = os.path.join(pasta, "registro.txt"), os.path.join(pasta, "registro-anterior.txt")
    try:
        os.replace(atual, antes)        # a falha costuma estar na abertura anterior
    except OSError:
        pass
    f = open(atual, "w", encoding="utf-8", buffering=1)
    sys.stdout = sys.stderr = f
    return f.name


def _aviso(texto):
    if sys.platform == "win32":
        import ctypes
        ctypes.windll.user32.MessageBoxW(None, texto, "BordAnalizer3D", 0x10)
    else:
        print(texto)


if __name__ == "__main__":
    if "--autoteste" in sys.argv:
        from bordanalizer.autoteste import rodar
        sys.exit(rodar())
    onde = ""
    try:
        if sys.stderr is None:
            onde = _registro()
        from bordanalizer.janela import executar
        sys.exit(executar(sys.argv))
    except Exception as e:
        import traceback
        traceback.print_exc()
        _aviso(f"O programa não conseguiu abrir.\n\n{type(e).__name__}: {e}" + (f"\n\nDetalhes em: {onde}" if onde else ""))
        sys.exit(1)
