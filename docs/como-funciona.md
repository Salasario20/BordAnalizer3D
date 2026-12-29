# Como funciona

[Voltar ao início](../README.md)

## Visão geral

```mermaid
flowchart LR
    subgraph Arquivos["Arquivos do projeto (somente leitura)"]
        P["Placa<br>KiCad, Altium, Eagle,<br>ODB++, IPC-2581"]
        S["Esquema<br>KiCad, Altium, Eagle"]
    end
    subgraph Python["Python"]
        L["Leitores<br>abrir.py e um módulo por formato"]
        M["Modelo comum<br>modelo.py: Placa"]
        G["Geometria<br>geometria.py: cobre por camada e rede"]
        C["Cena<br>cena.py: formas para o 3D"]
        D["Dados<br>dados.py: componente e rede"]
        E["Esquema<br>esquema.py: desenho e ligação com a placa"]
        J["Janela e ponte<br>janela.py, sessao.py"]
    end
    R["Rust<br>nativo/: leitor do texto do KiCad"]
    subgraph Tela["Tela (Qt WebEngine)"]
        A["app.js<br>seleção, painéis, busca"]
        T["palco.js<br>3D por camada, three.js"]
        Q["esquema.js<br>desenho em canvas 2D"]
    end
    P --> L --> M --> G --> C --> J
    M --> D --> J
    S --> E --> J
    L -. usa .-> R
    E -. usa .-> R
    J <--> A
    A --> T
    A --> Q
```

O Python lê os arquivos e prepara os dados. A tela só desenha e descobre onde foi o clique. Não existe caminho de escrita para os arquivos do projeto: a ponte entre a tela e o Python (`Ponte`, em `janela.py`) só oferece pedidos de leitura.

## Da placa ao 3D

1. **Leitura.** Cada formato tem um leitor que produz o mesmo modelo (`Placa`): camadas, trilhas, pads, planos, furos, componentes e serigrafia, em milímetros, com o Y para cima.
2. **União do cobre.** `Geo.cobre` junta, para cada par camada e rede, as trilhas, os pads e os planos em áreas. A união é feita pela biblioteca GEOS (C++), em paralelo.
3. **Cena.** `cena.montar` converte as áreas em polígonos e grava um JSON com **todas** as camadas de cobre, os furos com a rede de cada via, os componentes e a serigrafia. O JSON vai para a tela por arquivo, não pela ponte, porque em placa grande tem vários megabytes.
4. **Malha por camada.** `palco.js` triangula os polígonos com o algoritmo earcut e monta **uma malha por camada**, não uma por rede. Uma tabela guarda que trecho dos triângulos pertence a cada rede. Assim o cobre de uma placa de 8 camadas custa 8 chamadas de desenho.
5. **Folhas isolantes.** Cada camada de cobre leva uma folha do substrato com a espessura até a camada seguinte. Empilhadas, as folhas refazem a placa. Separadas, mostram cada camada.

### Profundidade das camadas

`cena.profundidades` percorre o empilhamento do arquivo e soma as espessuras acima de cada camada de cobre. O resultado é ajustado à espessura total da placa. Sem empilhamento no arquivo, as camadas são distribuídas por igual.

### O clique na placa

O clique vira um raio. O primeiro objeto atingido decide:

- **componente**: seleciona o componente;
- **cobre**: o índice do triângulo atingido é procurado, por busca binária, na tabela de trechos da camada, o que dá a rede;
- **folha isolante**: nada é selecionado, porque ela cobre o que está atrás.

Para a rede, a tela envia ao Python o ponto e a camada. `dados.ponto_clicado` responde o que há ali: pino de componente, via, trilha com a largura, ou plano.

### Destaque da rede

Os triângulos da rede são copiados de cada camada visível para uma malha própria, com a cor da camada. Com a placa montada, o destaque das camadas de dentro é desenhado através da placa. Com as camadas separadas, vale a profundidade real. As vias da rede são cilindros de uma face à outra.

## Do esquema à placa

O esquema é ligado à placa pelas **ligações**, não pelos nomes das redes:

1. Os fios que se tocam formam grupos (estrutura de união de conjuntos). Rótulos, símbolos de alimentação, pinos hierárquicos e portas unem grupos.
2. Cada grupo alcança pinos de componentes: pares de referência e número do pino.
3. Para cada pino, a placa informa a rede. O grupo recebe a rede mais votada entre os pinos que alcança.

Isso funciona mesmo quando o nome da rede na placa é diferente do rótulo no esquema, como em redes sem nome (`Net-(U5-PF0)`).

O esquema é recusado como "de outro projeto" quando menos da metade dos componentes com pinos existe na placa, ou quando mais de 30 % dos pinos levam a redes que não coincidem.

No Altium, o componente do esquema é ligado ao da placa pelo identificador único do projeto, e os canais repetidos viram folhas separadas.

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

Medidos no ambiente de desenvolvimento, em processador sem placa de vídeo (desenho 3D por software). Em um computador com GPU, o desenho é muito mais rápido que os valores abaixo. Os tempos do Python e da montagem da tela não dependem da GPU.

| Placa | Camadas | Trilhas | Leitura e união do cobre | Cena |
|---|---|---|---|---|
| bitaxeUltra | 4 | 933 | 0,2 s | 0,2 s |
| HackRF One | 4 | 3 817 | 0,7 s | 1,0 s |
| Jetson Nano baseboard | 8 | 16 020 | 1,5 a 2,0 s | 1,0 s |

Na placa de 8 camadas, a cena tem 3,6 MB, a tela leva 0,4 s para montar as malhas e o quadro tem cerca de 297 mil triângulos. Destacar o GND em todas as camadas leva 14 ms.

### Onde está o trabalho pesado

| Parte | Feita em |
|---|---|
| Leitura do texto dos arquivos do KiCad | Rust (`nativo/src/arvore.rs`) |
| União do cobre | GEOS, em C++, chamada pela biblioteca shapely |
| Triangulação e desenho | JavaScript compilado pelo motor V8, e GPU |
| Conversão dos modelos STEP | OpenCascade em WebAssembly, fora da linha da tela |

A parte em Python orquestra essas etapas e converte formatos.

## Segurança dos arquivos

- A tela roda em Qt WebEngine com política de conteúdo restrita: só carrega arquivos locais do próprio programa.
- Todo texto vindo da placa ou do esquema entra na tela por `textContent` ou é desenhado em canvas. Nenhum texto do arquivo é interpretado como HTML.
- XML com definição de entidade é recusado. Arquivos compactados têm limite de tamanho.
- Um teste copia o projeto para uma pasta, abre a placa e o esquema, monta a cena e confere que nenhum arquivo do projeto mudou ou apareceu.

## Limites conhecidos

| Limite | Motivo |
|---|---|
| Vias cegas e enterradas aparecem de face a face no destaque | O modelo `Furo` não guarda a camada inicial e a final da via |
| Altura aproximada dos componentes sem modelo 3D | A altura é estimada pelo tipo e pelo encapsulamento |
| Sem Gerber e sem boardview de assistência técnica | Gerber não traz componentes nem redes. Os formatos de boardview não têm leitor |
| Esquema do KiCad 5 ou anterior | O formato antigo não tem leitor |
| No máximo 200 folhas de esquema | Limite de proteção contra arquivos com defeito |
