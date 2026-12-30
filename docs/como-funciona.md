# Como funciona

[Voltar ao início](../README.md) · [English](como-funciona.en.md)

## Visão geral

```mermaid
flowchart LR
    subgraph Arquivos["Arquivos do projeto (somente leitura)"]
        P["Placa<br>KiCad, Altium, Eagle,<br>ODB++, IPC-2581"]
        S["Esquema<br>KiCad, Altium, Eagle"]
    end
    subgraph Rust["BordAnalizer3D.exe (Rust)"]
        L["Leitores<br>abrir.rs e leitores/"]
        M["Modelo comum<br>modelo.rs: Placa"]
        G["Cobre<br>cobre.rs e geo.rs"]
        C["Cena<br>cena.rs: formas para o 3D"]
        D["Dados<br>dados.rs: componente e rede"]
        E["Esquema<br>esquema/: desenho e ligação com a placa"]
        O["Sessão e ponte<br>sessao.rs, ponte.rs"]
        H["Servidor local<br>servidor.rs, só 127.0.0.1"]
        J["Janela nativa<br>janela.rs: tao e wry"]
    end
    subgraph Tela["Tela (página dentro da janela)"]
        A["app.js<br>seleção, painéis, busca"]
        T["palco.js<br>3D por camada, three.js"]
        Q["esquema.js<br>desenho em canvas 2D"]
    end
    P --> L --> M --> G --> C --> O
    M --> D --> O
    S --> E --> O
    O <--> H
    H <-->|HTTP, com chave| A
    J -. mostra .-> A
    A --> T
    A --> Q
```

O Rust lê os arquivos e prepara os dados. A tela só desenha e descobre onde foi o clique. Não existe caminho de escrita para os arquivos do projeto: os pedidos que a tela pode fazer (`ponte.rs`) são todos de leitura.

## As partes do programa

| Arquivo | O que faz | Linhas |
|---|---|---|
| `src/abrir.rs` | Descobre o formato pelo conteúdo do arquivo e chama o leitor. Trata `.zip` de projeto, pasta e projeto do KiCad ou do Altium | 380 |
| `src/leitores/kicad.rs` | Placa do KiCad 6 em diante, com o texto da serigrafia | 650 |
| `src/leitores/altium.rs` | Placa do Altium (`.PcbDoc`), com planos internos e modelos 3D embutidos | 940 |
| `src/leitores/eagle.rs` e `malhas.rs` | Placa do Eagle e do Fusion. O Eagle não grava o preenchimento dos planos: `malhas.rs` calcula | 710 |
| `src/leitores/odb.rs` | ODB++ em `.tgz`, `.zip` ou pasta, com o compactador antigo `.Z` | 1 040 |
| `src/leitores/ipc2581.rs` | IPC-2581, com planos em negativo | 475 |
| `src/esquema/` | Esquema do KiCad, do Altium e do Eagle, e a ligação com a placa | 2 240 |
| `src/geo.rs` e `cobre.rs` | União, diferença, folga e simplificação de polígonos; cobre por camada e rede | 460 |
| `src/cena.rs` | Formas que a tela desenha em 3D, já em triângulos | 400 |
| `src/dados.rs` | O que o painel **Dados** mostra | 150 |
| `src/modelos.rs` | Escolhe o modelo 3D de cada componente | 320 |
| `src/sessao.rs` | A placa aberta, as opções guardadas e os arquivos recentes | 250 |
| `src/ponte.rs` e `servidor.rs` | Os pedidos da tela e o servidor que os atende | 430 |
| `src/janela.rs` | A janela nativa | 85 |
| `src/idioma.rs` e `idiomas/` | Textos em português, inglês, alemão e francês | 130 |
| `tela/` | A tela: `app.js`, `palco.js` (3D), `esquema.js`, `leitor.js` e `malha.js` (modelos STEP) | 940 |

## Da placa ao 3D

1. **Leitura.** Cada formato tem um leitor que produz o mesmo modelo (`Placa`): camadas, trilhas, pads, planos, furos, componentes e serigrafia, em milímetros, com o Y para cima.
2. **União do cobre.** `cobre::unir` junta, para cada par camada e rede, as trilhas, os pads e os planos em áreas. A união é feita pela biblioteca `i_overlay`. Cada par é uma tarefa própria do `rayon`, que monta as formas e faz a união; os pares maiores vão primeiro.
3. **Cena.** `cena::montar` recorta os furos (só os que tocam cada área), simplifica os contornos e **triangula** tudo em paralelo, com a biblioteca `earcut`. O resultado é um arquivo binário (`/tmp/cena.bin`): um índice em JSON com os componentes, os furos e as camadas, seguido dos blocos de posições e índices de cada malha. A tela busca o arquivo uma vez e o programa o tira da memória.
4. **Malha por camada.** `palco.js` não calcula geometria: cria vistas sobre os blocos recebidos, sem cópia, e entrega à placa de vídeo. Cada camada de cobre é **uma malha**, não uma por rede, e uma tabela guarda que trecho dos triângulos pertence a cada rede. Com a placa fechada, o cobre das camadas de dentro não é desenhado, porque a folha de cima o tapa.
5. **Folhas isolantes.** Cada camada de cobre leva uma folha do substrato com a espessura até a camada seguinte. A malha da folha é uma só, com 1 mm de altura, esticada em cada camada. Empilhadas, as folhas refazem a placa. Separadas, mostram cada camada.
6. **Componentes em lotes.** Todas as cópias de uma mesma forma com o mesmo material saem numa chamada de desenho (`InstancedMesh`). Um componente sem modelo 3D é feito de caixas, cilindros e discos esticados, e uma placa inteira usa três formas. Um modelo 3D de verdade tem a cor em cada vértice e no máximo duas malhas, plástico e metal; quinhentos capacitores iguais custam duas chamadas. Cada lote tem um segundo desenho para os componentes apagados enquanto há seleção.
7. **Nomes.** Os nomes dos componentes de uma face ficam numa imagem só e são desenhados numa chamada, com tamanho constante na tela.

### Profundidade das camadas

`cena::profundidades` percorre o empilhamento do arquivo e soma as espessuras acima de cada camada de cobre. O resultado é ajustado à espessura total da placa. Sem empilhamento no arquivo, as camadas são distribuídas por igual.

### O clique na placa

O clique vira um raio. O primeiro objeto atingido decide:

- **componente**: seleciona o componente;
- **cobre**: o índice do triângulo atingido é procurado, por busca binária, na tabela de trechos da camada, o que dá a rede;
- **folha isolante**: nada é selecionado, porque ela cobre o que está atrás.

Para a rede, a tela envia ao programa o ponto e a camada. `dados::ponto_clicado` responde o que há ali: pino de componente, via, trilha com a largura, ou plano.

### Destaque da rede

Os triângulos da rede são copiados de cada camada visível para uma malha própria, com a cor da camada. Com a placa montada, o destaque das camadas de dentro é desenhado através da placa. Com as camadas separadas, vale a profundidade real. As vias da rede são cilindros de uma face à outra.

## Do esquema à placa

O esquema é ligado à placa pelas **ligações**, não pelos nomes das redes:

1. Os fios que se tocam formam grupos (estrutura de união de conjuntos, `Uniao` em `esquema/mod.rs`). Rótulos, símbolos de alimentação, pinos hierárquicos e portas unem grupos.
2. Cada grupo alcança pinos de componentes: pares de referência e número do pino.
3. Para cada pino, a placa informa a rede. O grupo recebe a rede mais votada entre os pinos que alcança.

Isso funciona mesmo quando o nome da rede na placa é diferente do rótulo no esquema, como em redes sem nome (`Net-(U5-PF0)`).

O esquema é recusado como "de outro projeto" quando menos da metade dos componentes com pinos existe na placa, ou quando mais de 30 % dos pinos levam a redes que não coincidem.

No Altium, o componente do esquema é ligado ao da placa pelo identificador único do projeto, e os canais repetidos viram folhas separadas.

## A janela e a tela

A tela é uma página: `web/index.html`, `web/estilo.css` e `web/app.js` (o código de `tela/` e o three.js em um arquivo só). Esses arquivos ficam **dentro do executável**.

Ao abrir, o programa:

1. cria um servidor HTTP em `127.0.0.1`, em uma porta livre escolhida pelo sistema;
2. sorteia uma **chave** de 32 caracteres para esta abertura;
3. abre a janela nativa (`tao`) com o componente de navegador do sistema (`wry`: WebView2 no Windows, WebKit no Linux e no macOS) apontado para esse endereço.

| Endereço | Uso |
|---|---|
| `GET /` e os arquivos da página | A tela. A chave vem escrita dentro de `index.html` |
| `POST /api/pedir/<nome>` | Um pedido da tela: `abrir`, `esquema`, `peca`, `rede`, `pecas_3d`, `guardar`, `idioma`… A resposta é JSON |
| `GET /api/eventos?n=N` | Avisos do programa para a tela. A consulta fica aberta até haver novidade: andamento da leitura, arquivo solto na janela, placa ou esquema salvo de novo |
| `GET /tmp/<arquivo>` | A cena 3D, o esquema e o pacote de modelos preparados para a tela |
| `GET /step/<número>` | Um modelo STEP que a placa pede, para a tela converter |

Os endereços `/api`, `/tmp` e `/step` só respondem a quem manda a chave no cabeçalho `X-Bord`, e só quando o pedido chega com o nome `127.0.0.1` ou `localhost`. Uma página de outro lugar, aberta no navegador do mesmo computador, não conhece a chave e não consegue ler a resposta que a traz.

**Por que HTTP e não uma ligação direta com a janela?** Porque assim a mesma tela funciona em três situações sem mudar uma linha: dentro da janela do programa, no navegador comum quando o WebView2 não existe, e no navegador sem monitor que os testes usam para clicar na tela de verdade.

### Sem WebView2

Se a janela não puder ser criada, o programa abre o mesmo endereço no navegador padrão e continua atendendo. Quando a página é fechada, as consultas param e o programa encerra depois de 45 segundos.

### Placa salva de novo

A cada 1,5 s o programa compara a data e o tamanho do arquivo da placa e dos arquivos do esquema. Quando mudam e depois ficam iguais por duas consultas seguidas (o programa de origem terminou de gravar), a tela recebe o aviso e recarrega, mantendo a câmera e a seleção.

## Modelos 3D

Para cada componente, `modelos.rs` procura nesta ordem:

1. o arquivo STEP indicado no projeto, na pasta do projeto ou no KiCad instalado;
2. no Altium, o modelo STEP embutido no `.PcbDoc`;
3. a biblioteca oficial do KiCad que acompanha o programa (`pecas3d.zip`, 6 600 modelos já convertidos);
4. para resistores, capacitores, indutores, diodos e LEDs de dois terminais vindos de outro programa, o modelo do tamanho escrito no encapsulamento (0402, 0603…).

Um arquivo STEP é convertido pela tela, com o OpenCascade compilado para WebAssembly, fora da linha da interface. O resultado fica guardado em `pecas3d/`, na pasta de dados, para a abertura seguinte.

## Medidas da rede

| Medida | Como é obtida |
|---|---|
| Comprimento | Soma de `hypot(x2 - x1, y2 - y1)` dos segmentos de trilha da rede |
| Larguras | Conjunto das larguras dos segmentos, arredondadas a 0,001 mm |
| Vias | Pads sem componente na rede, contados por posição |
| Plano de cobre | Área dos planos da rede na camada, com os recortes descontados |
| Papel | GND pelo nome da rede. Alimentação pelo nome e pela propagação através de fusíveis e ferrites. Sinal nos demais casos |

Os testes conferem o comprimento, as larguras e a contagem de trilhas contra os mesmos números extraídos do arquivo `.kicad_pcb` por expressão regular, um caminho independente do leitor do programa.

## Tempos medidos

Medidos em um computador de 2 núcleos com `BordAnalizer3D --tempos ARQUIVO`: do início da leitura até a cena pronta para a tela. É o melhor de três medidas. A versão 0.2 foi medida com o mesmo modo, acrescentado ao código dela.

| Placa | Camadas | Trilhas | Versão 0.2 | Versão 0.3 | Memória no pico, 0.2 | Memória no pico, 0.3 |
|---|---|---|---|---|---|---|
| Sniffer-CAN | 2 | 301 | 0,035 s | 0,032 s | 17 MB | 16 MB |
| HackRF One | 4 | 3 817 | 0,57 s | 0,18 s | 76 MB | 54 MB |
| Jetson Nano baseboard | 8 | 16 020 | 0,95 s | 0,32 s | 314 MB | 60 MB |
| Jetson AGX Thor baseboard (arquivo de 85 MB) | 10 | 47 627 | 4,1 s | 1,3 s | 958 MB | 186 MB |

Na versão 0.1, em Python, a placa de 8 camadas levava 3,4 s.

A tela, medida com a placa aberta e parada:

| Placa | Chamadas de desenho por quadro, 0.2 | 0.3 | Triângulos por quadro, 0.2 | 0.3 | Tempo da tela para montar o 3D, 0.2 | 0.3 |
|---|---|---|---|---|---|---|
| Sniffer-CAN | 124 | 46 | 42 mil | 42 mil | menos de 0,1 s | menos de 0,1 s |
| HackRF One | 838 | 34 | 348 mil | 297 mil | 0,32 s | menos de 0,1 s |
| Jetson Nano baseboard | 743 | 40 | 297 mil | 186 mil | 0,30 s | 0,05 s |
| Jetson AGX Thor baseboard | 2 204 | 46 | 1,08 milhão | 587 mil | 2,4 s | 0,23 s |

As chamadas de desenho e os triângulos são contados pelo próprio three.js e não dependem do computador. O tempo de cada quadro depende da placa de vídeo e **não foi medido em placa de vídeo real**: os testes rodam com desenho 3D por software. Destacar o GND em todas as camadas leva 12 ms na placa de 8 camadas e 37 ms na de 10.

### De onde veio o ganho da versão 0.3

| Mudança | Efeito |
|---|---|
| O leitor do KiCad não copia mais cada item do arquivo: os textos apontam para o próprio arquivo lido, e cada `(xy x y)` vira dois números | Leitura 2 vezes mais rápida e um terço da memória |
| Do primeiro nível do arquivo só os itens pequenos ficam lidos. Trilhas, vias, planos e componentes são lidos em paralelo, na hora de usar | A memória deixa de crescer com o tamanho do arquivo |
| Só os furos que tocam uma área entram no recorte dela, e o recorte roda em paralelo | Preparo da cena 4 a 6 vezes mais rápido |
| Uma tarefa por par camada e rede na união do cobre | A união passa a usar todos os núcleos. Antes, a lista ordenada por tamanho deixava o peso num núcleo só |
| Triangulação em Rust, em paralelo, e cena em binário | A tela monta o 3D em um décimo do tempo |
| Componentes em lotes instanciados, nomes numa imagem só, cobre interno oculto com a placa fechada | De centenas ou milhares de chamadas de desenho para cerca de 40 |
| Arquivos da tela guardados em gzip dentro do executável e entregues comprimidos | Executável de 15 MB para 10 MB |

### Onde está o trabalho pesado

| Parte | Feita em |
|---|---|
| Leitura dos arquivos de placa e de esquema | Rust |
| União do cobre, folgas e planos em negativo | Rust (`i_overlay`), em paralelo |
| Ligação do esquema com a placa e dados dos painéis | Rust |
| Recorte dos furos, simplificação e triangulação | Rust (`i_overlay` e `earcut`), em paralelo |
| Desenho | Placa de vídeo, com as malhas entregues prontas. O JavaScript só organiza a cena |
| Conversão dos modelos STEP | OpenCascade em WebAssembly, fora da linha da tela |

## Conferência contra a versão em Python

A versão 0.1, em Python, serviu de referência. Para cada parte, as duas versões leram o mesmo arquivo e os resultados foram comparados campo a campo, com tolerância só onde o método de cálculo difere (área de cobre unida: 0,4 %):

| O que foi comparado | Arquivos | Resultado |
|---|---|---|
| Placa lida (camadas, trilhas, pads, planos, furos, componentes, serigrafia) e cobre unido | 18 KiCad e IPC-2581, 9 Eagle, 4 Altium, 6 ODB++ | Iguais |
| Esquema ligado à placa | 21 projetos com esquema | Iguais. Em um projeto, 9 medidas diferem em 0,01 mm por arredondamento |
| Cena 3D | 28 placas | Iguais em 24. Em 4, a área de cobre ou de serigrafia difere em até 1 %, pela simplificação do contorno |
| Modelo 3D escolhido para cada componente | 28 placas | Iguais |
| Dados de componente e de rede, com cliques | 116 casos em 6 placas | Iguais |

Arquivos cortados no meio ou corrompidos são recusados com mensagem nas duas versões. Em parte deles a mensagem é diferente, porque as bibliotecas que abrem arquivos compactados param em pontos diferentes.

A comparação pode ser repetida com `tools/comparar_versoes.py`.

## Segurança dos arquivos

- Não há pedido de escrita. Os únicos arquivos que o programa grava ficam na pasta de dados dele e na pasta temporária do sistema.
- A página tem política de conteúdo restrita: só carrega o que vem do próprio programa.
- Todo texto vindo da placa ou do esquema entra na tela por `textContent` ou é desenhado em canvas. Nenhum texto do arquivo é interpretado como HTML.
- XML com definição de entidade é recusado. Arquivos compactados têm limite de tamanho.
- Um arquivo com defeito não derruba o programa: a leitura de cada formato é isolada, e a falha vira mensagem.
- Um teste copia o projeto para uma pasta, abre a placa e o esquema, monta a cena e confere que nenhum arquivo do projeto mudou ou apareceu.

## Limites conhecidos

| Limite | Motivo |
|---|---|
| Vias cegas e enterradas aparecem de face a face no destaque | O modelo `Furo` não guarda a camada inicial e a final da via |
| Altura aproximada dos componentes sem modelo 3D | A altura é estimada pelo tipo e pelo encapsulamento |
| Sem Gerber e sem boardview de assistência técnica | Gerber não traz componentes nem redes. Os formatos de boardview não têm leitor |
| Esquema do KiCad 5 ou anterior | O formato antigo não tem leitor |
| No máximo 200 folhas de esquema | Limite de proteção contra arquivos com defeito |
| O tempo de cada quadro não foi medido em placa de vídeo real | Os testes rodam sem placa de vídeo. A contagem de chamadas de desenho e de triângulos é exata; os quadros por segundo dependem do computador |
