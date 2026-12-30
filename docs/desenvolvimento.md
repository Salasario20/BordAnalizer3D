# Desenvolvimento

[Voltar ao início](../README.md) · [English](desenvolvimento.en.md)

## Compilar e rodar

Requisito: o Rust estável atual ([rustup.rs](https://rustup.rs)). O projeto é compilado e testado com a versão 1.100.

| Sistema | O que mais instalar |
|---|---|
| Windows | Nada. O WebView2 já faz parte do Windows 11 e do Windows 10 atualizado |
| Linux (Debian, Ubuntu) | `sudo apt install libgtk-3-dev libwebkit2gtk-4.1-dev` |
| macOS | Nada. A janela usa o WebKit do sistema. Esta plataforma compila, mas não é testada |

```sh
cargo run --release                                    # abre o programa
cargo run --release -- testes/Sniffer-CAN.kicad_pcb    # abre já com uma placa
cargo run --release -- --autoteste                     # confere se o programa está inteiro
```

O arquivo `web/app.js` já vem pronto no repositório. Ele só precisa ser gerado de novo quando algo em `tela/` muda.

A biblioteca de modelos 3D (`dados/pecas3d.zip`, 70 MB) é procurada ao lado do executável. Rodando pelo `cargo`, aponte para ela:

```sh
BORD_PECAS3D=dados/pecas3d.zip cargo run --release -- testes/Sniffer-CAN.kicad_pcb
```

Sem ela o programa funciona, e os componentes sem modelo no projeto aparecem com a forma simplificada.

## Estrutura

| Pasta ou arquivo | Conteúdo |
|---|---|
| `src/main.rs` | Entrada do programa e os modos da linha de comando |
| `src/abrir.rs` | Decide o leitor pelo conteúdo do arquivo |
| `src/leitores/` | Um leitor de placa por formato: `kicad.rs`, `altium.rs`, `eagle.rs`, `odb.rs`, `ipc2581.rs`. `malhas.rs` preenche planos que o arquivo traz vazios |
| `src/modelo.rs` | Modelo comum da placa |
| `src/geo.rs`, `src/cobre.rs` | Operações com polígonos e cobre unido por camada e rede |
| `src/cena.rs` | Formas para o 3D, com todas as camadas |
| `src/dados.rs` | Dados do componente e da rede para o painel |
| `src/esquema/` | Leitura do esquema (`kicad.rs`, `altium.rs`, `eagle.rs`) e ligação com a placa (`mod.rs`) |
| `src/modelos.rs` | Modelos 3D dos componentes |
| `src/sessao.rs` | Placa aberta, esquema e o que fica guardado |
| `src/ponte.rs` | Os pedidos da tela |
| `src/servidor.rs` | Servidor HTTP local que atende a tela |
| `src/janela.rs` | Janela nativa (recurso `janela` do Cargo, ligado por padrão) |
| `src/idioma.rs`, `idiomas/` | Textos em português, inglês, alemão e francês |
| `src/testes.rs` | Testes automáticos |
| `tela/` | Código da tela: `app.js`, `palco.js`, `esquema.js`, `leitor.js`, `malha.js` |
| `web/` | O que a tela carrega, e que vai dentro do executável: `index.html`, `estilo.css`, `app.js` gerado, fontes e o leitor de STEP |
| `dados/` | Biblioteca de modelos 3D, letras da serigrafia e o ícone da janela |
| `testes/` | Placas de teste |
| `tools/` | Geração da tela, textos, teste da tela, instalador e comparação entre versões |

[Como funciona](como-funciona.md) explica o papel de cada parte.

## Modos da linha de comando

| Comando | O que faz |
|---|---|
| `BordAnalizer3D [ARQUIVO]` | Abre a janela, com a placa se houver |
| `--servidor [--porta N] [--chave C] [--pasta DIR] [ARQUIVO]` | Não abre janela: escreve o endereço e atende a tela pelo navegador. Usado no teste da tela |
| `--pasta DIR` | Usa outra pasta de dados no lugar de `%APPDATA%\BordAnalizer3D` |
| `--autoteste` | Lê uma placa mínima, monta o 3D, confere os dados, os arquivos da tela e a biblioteca de modelos |
| `--resumo ARQUIVO` | Resumo da placa, em JSON |
| `--despejar ARQUIVO [--sem-cobre]` | Tudo o que o leitor tirou do arquivo, resumido, e a área de cobre por camada e rede |
| `--cena ARQUIVO` | A cena 3D que a tela recebe |
| `--esquema ARQUIVO [ESQUEMA]` | O esquema já ligado à placa |
| `--peca ARQUIVO REF` e `--rede ARQUIVO REDE [X Y CAMADA]` | O que o painel **Dados** mostra |
| `--modelos ARQUIVO` | O modelo 3D escolhido para cada componente |
| `--trilhas ARQUIVO` | As trilhas, com camada e rede |
| `--tempos ARQUIVO` | O tempo de cada etapa da abertura (leitura, união do cobre, cena, triangulação), o pico de memória e a maior diferença de área entre os triângulos e o contorno. Serve para medir otimizações |
| `--versao` | A versão |

No Windows o executável é do tipo "janela", sem console. A saída desses modos aparece quando é redirecionada: `BordAnalizer3D.exe --resumo placa.kicad_pcb > resumo.json`.

Com a variável `BORD_DEPURAR` definida, a janela aceita as ferramentas de desenvolvedor do navegador embutido (botão direito, **Inspecionar**).

## Testes

```sh
cargo test --release           # 38 testes, menos de 1 segundo depois de compilado
python tools/textos.py         # textos sem tradução: tem de mostrar 0 e 0 nos três idiomas
python tools/conferir_links.py # links e imagens da documentação
```

Os testes de `src/testes.rs` cobrem a leitura, a cena com camadas internas, os dados do componente e da rede, o ponto clicado, o esquema, as opções guardadas, os arquivos recusados ou cortados, as traduções e os pedidos da tela. As medidas da rede são conferidas contra números extraídos do arquivo por um caminho independente do leitor.

A cada envio para o GitHub, o fluxo `.github/workflows/testes.yml` roda em Linux e em Windows: os testes, o autoteste, os modos de conferência e **a janela de verdade**, que abre uma placa e só passa quando a tela avisa que montou os 43 componentes. Depois, no Windows, monta o instalador, instala em uma pasta de teste e roda o autoteste do programa instalado.

### Teste da tela

```sh
pip install PySide6
xvfb-run -a -s "-screen 0 1700x1000x24" python tools/prints.py [PLACA_DE_4_CAMADAS]
```

`tools/prints.py` sobe o programa no modo `--servidor`, abre a tela em um navegador sem monitor e confere 30 comportamentos: seleção nos dois lados, clique em trilhas reais das duas faces e de uma camada interna, painéis, busca, camadas, atualização quando a placa é salva de novo e os quatro idiomas. No fim, grava as imagens de `docs/img/`. O PySide6 entra só aqui, como navegador de teste.

### Comparação com a versão 0.1

`tools/comparar_versoes.py` roda a versão em Python e esta para o mesmo arquivo e compara o resultado campo a campo. As instruções estão no começo do arquivo. Vale usar ao mexer em um leitor: a versão 0.1 continua no histórico do Git (`8264bff`).

## Gerar a tela

Requisito: Node.js.

```sh
mkdir /tmp/t3 && cd /tmp/t3 && npm install three@0.188.0 esbuild@0.28.2
sh tools/tela.sh /tmp/t3          # escreve web/app.js
```

As versões estão em `tela/package.json`. Depois de gerar, compile de novo: os arquivos de `web/` entram no executável na compilação.

## Textos e idiomas

O texto em português é a chave. No Rust, `t!("Texto com {0}", valor)` e `erro!("Mensagem com {0}", valor)`. Na tela, `tr('Texto')` ou ``tr`Texto com ${valor}` ``. Os textos fixos de `index.html` são traduzidos na carga.

Depois de criar ou mudar um texto, inclua a tradução em `idiomas/en.json`, `de.json` e `fr.json`. `python tools/textos.py` lista o que falta e o que sobrou, e o fluxo de testes falha se houver algum.

Regras de redação dos textos do programa: termos técnicos, frase iniciada por maiúscula, voz impessoal e mensagem que diga o que fazer.

## Instalador do Windows

### No GitHub

O fluxo de testes monta `BordAnalizer3D-Setup-x.y.z.exe` e o `.zip` em toda execução e os deixa como artefato por 30 dias. Para **publicar** na página de versões:

1. Mude `version` em `Cargo.toml` e escreva a entrada da versão em `CHANGELOG.md`.
2. Envie com `[publicar]` na mensagem do commit.

O fluxo cria a marca `vX.Y.Z` e a versão, com o texto do `CHANGELOG.md` (`tools/notas.py`) e os dois arquivos. Se a versão já existe, nada é publicado.

### No Linux

```sh
rustup target add x86_64-pc-windows-gnu
sudo apt install mingw-w64 nsis zip
sh tools/instalador.sh PASTA_DE_SAIDA
```

O executável feito com o MinGW precisa da `WebView2Loader.dll` ao lado dele. O roteiro a copia da biblioteca `webview2-com-sys`. O executável feito no Windows com o compilador da Microsoft traz essa ligação dentro dele.

## Versões

A versão segue `MAIOR.MENOR.CORREÇÃO` e fica em `Cargo.toml`. Cada versão tem uma entrada em [CHANGELOG.md](../CHANGELOG.md).
