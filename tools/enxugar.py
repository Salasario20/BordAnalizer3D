"""Monta o runtime do Windows só com o que o programa usa.  Uso: enxugar.py RUNTIME_CHEIO RUNTIME_FINAL"""
import os, shutil, sys
import pefile

ORIG, DEST = map(os.path.abspath, sys.argv[1:3])
SP = os.path.join(ORIG, "Lib", "site-packages"); QT = os.path.join(SP, "PySide6")
MOD = ["QtCore", "QtGui", "QtWidgets", "QtNetwork", "QtWebChannel", "QtWebEngineCore", "QtWebEngineWidgets", "QtPrintSupport"]
PLUG = {"platforms": ["qwindows.dll"], "imageformats": ["qico.dll", "qjpeg.dll"], "styles": None, "tls": None}


def deps(arq):
    p = pefile.PE(arq, fast_load=True)
    p.parse_data_directories([pefile.DIRECTORY_ENTRY["IMAGE_DIRECTORY_ENTRY_IMPORT"], pefile.DIRECTORY_ENTRY["IMAGE_DIRECTORY_ENTRY_DELAY_IMPORT"]])
    r = [e.dll.decode() for k in ("DIRECTORY_ENTRY_IMPORT", "DIRECTORY_ENTRY_DELAY_IMPORT") for e in getattr(p, k, [])]
    p.close()
    return r


disp = {f.lower(): f for f in os.listdir(QT) if f.lower().endswith(".dll")}
fila = [f"{m}.pyd" for m in MOD] + ["QtWebEngineProcess.exe"]
for d, arqs in PLUG.items():
    p = os.path.join(QT, "plugins", d)
    fila += [os.path.join("plugins", d, a) for a in (arqs or os.listdir(p)) if a.endswith(".dll") and os.path.exists(os.path.join(p, a))]
usa = set()
while fila:
    f = fila.pop()
    if f in usa:
        continue
    usa.add(f)
    fila += [disp[d.lower()] for d in deps(os.path.join(QT, f)) if d.lower() in disp]
usa |= {f for f in os.listdir(QT) if f.startswith(("msvcp", "vcruntime", "concrt")) or f in ("__init__.py", "_config.py", "_git_pyside_version.py", "py.typed")}
usa |= {os.path.join("resources", f) for f in os.listdir(os.path.join(QT, "resources")) if "debug" not in f and "devtools" not in f}
loc = os.path.join("translations", "qtwebengine_locales")
usa |= {os.path.join(loc, f) for f in ("pt-BR.pak", "en-US.pak") if os.path.exists(os.path.join(QT, loc, f))}
usa |= {os.path.join("translations", f) for f in ("qtbase_pt_BR.qm", "qt_pt_BR.qm") if os.path.exists(os.path.join(QT, "translations", f))}

FORA_SP = {"PySide6", "pip", "setuptools", "wheel", "_distutils_hack", "distutils-precedence.pth"}
FORA_LIB = {"site-packages", "test", "idlelib", "tkinter", "turtledemo", "ensurepip", "lib2to3", "pydoc_data", "venv"}
FORA_RAIZ = {"tcl", "include", "libs", "Scripts", "share"}
if os.path.exists(DEST):
    sys.exit(f"{DEST} já existe: use uma pasta nova")
os.makedirs(DEST)
for f in os.listdir(ORIG):
    if f in FORA_RAIZ or f == "Lib":
        continue
    o = os.path.join(ORIG, f)
    if os.path.isdir(o):
        shutil.copytree(o, os.path.join(DEST, f), ignore=lambda d, n: [x for x in n if x.startswith(("tcl", "tk", "_tkinter", "_test")) or x.endswith(".pdb")])
    else:
        shutil.copy2(o, DEST)
ig = shutil.ignore_patterns("__pycache__", "tests", "test", "*.pyi", "*.lib", "*.h", "*.pdb")
shutil.copytree(os.path.join(ORIG, "Lib"), os.path.join(DEST, "Lib"), ignore=lambda d, n: set(ig(d, n)) - ({"test"} if "numpy" in d else set()) | ({x for x in n if x in FORA_LIB} if d == os.path.join(ORIG, "Lib") else set()))
for f in os.listdir(SP):
    if f in FORA_SP or f.startswith(("pip-", "setuptools-", "wheel-")) or f == "bin":
        continue
    o = os.path.join(SP, f); d = os.path.join(DEST, "Lib", "site-packages", f)
    shutil.copytree(o, d, ignore=shutil.ignore_patterns("__pycache__", "tests", "*.pyi", "*.lib", "*.h", "*.pdb")) if os.path.isdir(o) else (os.makedirs(os.path.dirname(d), exist_ok=True), shutil.copy2(o, d))
for f in sorted(usa):
    o = os.path.join(QT, f)
    if os.path.exists(o):
        d = os.path.join(DEST, "Lib", "site-packages", "PySide6", f); os.makedirs(os.path.dirname(d), exist_ok=True); shutil.copy2(o, d)
print(len(usa), "arquivos do Qt:", " ".join(sorted(x for x in usa if x.endswith(".dll") and os.sep not in x)))
