# Desenvolvimento

[Voltar ao início](../README.md)

## Rodar pelo código

Requisitos: Python 3.12 ou posterior e o Rust ([rustup.rs](https://rustup.rs)).

```sh
pip install -r requirements-dev.txt
python tools/compilar_nucleo.py        # compila nativo/ para este computador
python main.py                         # abre o programa
python main.py caminho/da/placa.kicad_pcb
python main.py --autoteste             # confere a instalação
```

O arquivo `bordanalizer/web/app.js` já vem pronto no repositório. Ele só precisa ser gerado de novo quando algo em `bordanalizer/web/fonte/` muda.

## Estrutura

| Pasta ou arquivo | Conteúdo |
|---|---|
| `main.py` | Entrada do programa |
| `bordanalizer/abrir.py` | Decide o leitor pelo conteúdo do arquivo |
| `bordanalizer/kicad_pcb.py`, `altium.py`, `eagle.py`, `odb.py`, `ipc2581.py` | Um leitor de placa por formato |
| `bordanalizer/modelo.py` | Modelo comum da placa |
| `bordanalizer/geometria.py` | Cobre por camada e rede |
| `bordanalizer/cena.py` | Formas para o 3D, com todas as camadas |
| `bordanalizer/dados.py` | Dados do componente e da rede para o painel |
| `bordanalizer/esquema.py`, `esquema_outros.py` | Leitura do esquema e ligação com a placa |
| `bordanalizer/modelos.py` | Modelos 3D dos componentes |
| `bordanalizer/sessao.py` | Placa aberta, esquema e o que fica guardado |
| `bordanalizer/janela.py` | Janela Qt e ponte com a tela |
| `bordanalizer/idioma.py`, `idiomas/` | Textos em português, inglês e alemão |
| `bordanalizer/web/fonte/` | Código da tela: `app.js`, `palco.js`, `esquema.js`, `leitor.js`, `malha.js` |
| `nativo/` | Biblioteca em Rust |
| `testes/` | Testes automáticos e placas de teste |
| `tools/` | Geração da tela, da biblioteca, das imagens e do instalador |

## Testes

```sh
python -m pytest testes        # 31 testes, cerca de 2 segundos
cargo test --release           # dentro de nativo/
python tools/textos.py         # textos sem tradução: tem de mostrar 0 e 0
```

Os testes de `testes/test_tudo.py` cobrem a leitura, a cena com camadas internas, os dados do componente e da rede, o ponto clicado, o esquema, as opções guardadas, os arquivos recusados e as traduções. As medidas da rede são conferidas contra números extraídos do arquivo por um caminho independente.

### Conferência da tela

```sh
xvfb-run -a -s "-screen 0 1700x1000x24" python tools/prints.py [PLACA_DE_4_CAMADAS]
```

`tools/prints.py` abre o programa de verdade, sem monitor, e confere 27 comportamentos: seleção nos dois lados, clique em trilhas reais das duas faces e de uma camada interna, painéis, busca, camadas e idiomas. No fim, grava as imagens de `docs/img/`.

## Gerar a tela

Requisitos: Node.js, com `three` e `esbuild` instalados em uma pasta qualquer.

```sh
mkdir /tmp/t3 && cd /tmp/t3 && npm install three esbuild
sh tools/tela.sh /tmp/t3
```

## Biblioteca em Rust

`nativo/` contém o leitor do texto do KiCad (parênteses aninhados), que devolve o conteúdo em JSON. O Python chama a biblioteca por `ctypes` (`bordanalizer/nucleo.py`).

```sh
sh tools/nativo.sh                # Linux: gera libnucleo.so e, com o mingw, nucleo.dll
python tools/compilar_nucleo.py   # qualquer sistema: gera a biblioteca do próprio computador
```

## Textos e idiomas

O texto em português é a chave. No Python, `T("Texto com {0}", valor)`. Na tela, `tr('Texto')` ou ``tr`Texto com ${valor}` ``. Os textos fixos de `index.html` são traduzidos na carga.

Depois de criar ou mudar um texto, inclua a tradução em `bordanalizer/idiomas/en.json` e `de.json`. `python tools/textos.py` lista o que falta e o que sobrou.

Regras de redação dos textos do programa: termos técnicos, frase iniciada por maiúscula, voz impessoal e mensagem que diga o que fazer.

## Instalador do Windows

O instalador é montado no Linux com o NSIS.

1. Prepare uma pasta `runtime` com o Python do Windows (pacote "embeddable" ou cópia de uma instalação) e as bibliotecas de `requirements.txt` instaladas em `Lib/site-packages`.
2. Coloque `pecas3d.zip`, a biblioteca de modelos 3D do KiCad já convertida, em `bordanalizer/`. Sem ela, o programa funciona e usa só os modelos da pasta do projeto e do KiCad instalado.
3. Gere a biblioteca e a tela: `sh tools/nativo.sh` e `sh tools/tela.sh /tmp/t3`.
4. Monte: `sh tools/instalador.sh CAMINHO/runtime PASTA_DE_SAIDA`.

O resultado é `BordAnalizer3D-Setup-x.y.z.exe`. A versão vem de `bordanalizer/__init__.py`.

## Versões

A versão segue `MAIOR.MENOR.CORREÇÃO`. Cada versão tem uma entrada em [CHANGELOG.md](../CHANGELOG.md).
