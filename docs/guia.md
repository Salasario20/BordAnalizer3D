# Guia de uso

[Voltar ao início](../README.md) · [English](guia.en.md) · [Deutsch](guia.de.md) · [Français](guia.fr.md)

## Sumário

1. [Abrir uma placa](#1-abrir-uma-placa)
2. [A tela](#2-a-tela)
3. [Selecionar: componente, pino e rede](#3-selecionar-componente-pino-e-rede)
4. [O painel Dados](#4-o-painel-dados)
5. [O painel Camadas](#5-o-painel-camadas)
6. [O esquema](#6-o-esquema)
7. [A placa em 3D](#7-a-placa-em-3d)
8. [Busca](#8-busca)
9. [Mover, recolher e fechar os painéis](#9-mover-recolher-e-fechar-os-painéis)
10. [Configurações](#10-configurações)
11. [Atalhos](#11-atalhos)
12. [Mensagens e o que fazer](#12-mensagens-e-o-que-fazer)
13. [Onde o programa guarda os dados](#13-onde-o-programa-guarda-os-dados)
14. [Desempenho](#14-desempenho)

## 1. Abrir uma placa

![Tela inicial](img/01-inicio.png)

Selecione **Abrir placa**, ou arraste o arquivo para a janela. `Ctrl+O` faz o mesmo.

| Programa de origem | Arquivo da placa | Esquema lido junto |
|---|---|---|
| KiCad 6 ou posterior | `.kicad_pcb` ou `.kicad_pro` | `.kicad_sch`, com as folhas hierárquicas |
| Altium | `.PcbDoc` ou `.PrjPcb` | `.SchDoc` do projeto |
| Eagle e Fusion | `.brd` | `.sch` |
| ODB++ | `.tgz`, `.tar`, `.gz`, `.zip`, ou a pasta arrastada para a janela | Não há esquema no formato |
| IPC-2581 | `.xml` ou `.cvg` | Não há esquema no formato |

O esquema é procurado na pasta da placa, com o mesmo nome. Se o nome for outro, use **Abrir esquema**: a escolha fica guardada para aquela placa.

Um esquema que não pertence à placa é recusado. O programa compara os componentes e os pinos dos dois arquivos: quando a maioria não coincide, o esquema não é carregado e a mensagem informa o motivo.

Os arquivos são abertos **somente para leitura**. Quando a placa ou o esquema é salvo de novo no programa de origem, a tela é atualizada sozinha e mantém a posição da câmera.

## 2. A tela

![Placa aberta, com o esquema à esquerda e o 3D à direita](img/02-aberta.png)

| Parte | Função |
|---|---|
| **Esquema** (esquerda) | Desenho do esquema, com zoom e arrasto |
| **Placa em 3D** (direita) | A placa, com as camadas, os componentes e a serigrafia |
| **Dados** (painel flutuante) | Dados do item selecionado |
| **Camadas** (painel flutuante) | Camadas de cobre e opções de exibição |
| **Barra de cima** | Busca, botões que mostram ou ocultam o esquema e os painéis, configurações e **Abrir placa** |

A divisória entre o esquema e a placa pode ser arrastada. Dois cliques nela dividem a janela ao meio.

Quando a placa não tem esquema, o 3D ocupa a janela inteira. O botão **Esquema** mostra a área do esquema, onde está o botão **Abrir esquema**.

## 3. Selecionar: componente, pino e rede

A seleção vale para os dois lados. O lado em que você clicou não se mexe. O outro lado vai até o item.

| Onde clicar | O que é selecionado |
|---|---|
| Corpo ou referência de um componente no esquema | O componente |
| Fio, rótulo ou pino no esquema | A rede |
| Componente na placa | O componente |
| Trilha, pad, via ou plano na placa | A rede. O painel informa o que há no ponto clicado e em que camada |
| Linha de um pino no painel **Dados** | O pino, marcado nos dois lados |
| Área vazia, ou `Esc` | Limpa a seleção |

![Componente selecionado](img/03-componente.png)

Com um item selecionado, os demais componentes da placa ficam translúcidos, para que o cobre apareça.

## 4. O painel Dados

### Sem seleção

Mostra o tamanho da placa, a espessura, as camadas de cobre, a quantidade de componentes e de redes, e os avisos da leitura do arquivo.

### Componente

- Tipo, encapsulamento, descrição, face, posição e rotação. A posição é a mesma mostrada no programa de origem.
- **Pinos**: número, nome e rede de cada pino. O nome vem do arquivo da placa ou, quando a placa não informa, do símbolo no esquema.

![Pino selecionado no painel, marcado no esquema e na placa](img/04-pino.png)

Clique na **linha** do pino para marcá-lo no esquema e na placa. Clique no **nome da rede** para selecionar a rede.

### Rede

![Rede de alimentação selecionada](img/05-rede.png)

| Campo | Significado |
|---|---|
| Etiqueta | **GND**, **Alimentação** ou **Sinal**. Para alimentação, a tensão indicada é a do nome da rede |
| Ponto selecionado na placa | Aparece quando a seleção veio de um clique na placa: pino, via, trilha com a largura, ou plano de cobre, e a camada |
| Pinos ligados | Quantidade de pinos de componentes na rede |
| Comprimento das trilhas | Soma do comprimento de todos os segmentos de trilha da rede |
| Larguras das trilhas | Todas as larguras usadas |
| Vias | Quantidade de vias da rede |
| Cobre por camada | Para cada camada: quantidade e comprimento das trilhas, larguras, e a área dos planos de cobre |
| Para onde a rede vai | Cada componente ligado, com os pinos. Um clique abre o componente |

O botão **←** volta ao item anterior. O histórico guarda os últimos 40 itens.

## 5. O painel Camadas

![Camadas separadas em uma placa de 4 camadas](img/11-separadas.png)

| Controle | Efeito |
|---|---|
| **Separar camadas** | Afasta as camadas umas das outras. Em 0 % a placa fica montada, na espessura real |
| Caixa de cada camada | Mostra ou oculta o cobre daquela camada e a folha isolante dela |
| **Isolar** | Mostra só aquela camada. Um segundo clique mostra todas |
| **Mostrar todas** | Liga todas as camadas |
| **Componentes** | Corpos dos componentes |
| **Referências** | Nomes sobre os componentes |
| **Serigrafia** | Desenho e texto da serigrafia |
| **Máscara de solda** | Desligada, mostra o cobre nu das faces e o substrato |
| **Substrato** | Desligado, deixa só o cobre |
| **Uma cor por camada** | Pinta cada camada com a cor da legenda |
| **Cor da máscara** | Azul, verde, preta, vermelha ou branca |

A posição de cada camada na espessura da placa vem do empilhamento do arquivo. Quando o arquivo não informa o empilhamento, as camadas são distribuídas por igual.

Ocultar a camada de cima também oculta o que está sobre ela: componentes, serigrafia e pads daquela face. O mesmo vale para a camada de baixo.

### Seguir uma rede entre as camadas

1. Selecione a rede.
2. Mova **Separar camadas**.

A rede aparece em cada camada com a cor da camada. As vias da rede aparecem como cilindros de uma face à outra.

![Cobre nu com o GND destacado em todas as camadas](img/14-cobre-nu.png)

### Ver uma camada interna

Selecione **Isolar** na camada e depois **De cima**. O clique no cobre funciona como nas faces.

![Camada interna isolada](img/13-camada-interna.png)

![Uma cor por camada](img/12-uma-cor-por-camada.png)

## 6. O esquema

| Ação | Como |
|---|---|
| Mover | Arrastar |
| Zoom | Roda do mouse, ou `+` e `-` com o esquema em foco |
| Folha inteira | **Enquadrar**, ou `Home` |
| Trocar de folha | Lista ao lado do nome do arquivo. O ponto **●** marca as folhas que contêm a seleção |
| Entrar em uma folha hierárquica | Clique no retângulo da folha |

Quando a seleção vem da placa, o esquema troca para a folha em que o item está e o enquadra.

## 7. A placa em 3D

| Ação | Como |
|---|---|
| Girar | Arrastar com o botão esquerdo |
| Mover | Arrastar com o botão direito |
| Zoom | Roda do mouse |
| Vistas prontas | **3D**, **De cima**, **De baixo** |

Os componentes aparecem com o modelo 3D do KiCad quando o projeto indica um. Os modelos vêm da pasta do projeto, do KiCad instalado ou da biblioteca incluída no programa. Um componente sem modelo aparece com forma simplificada, e a quantidade é informada no canto de baixo.

Com painéis abertos sobre a placa, a imagem é centrada na faixa livre entre eles.

## 8. Busca

![Busca por "can"](img/06-busca.png)

`Ctrl+F` leva o cursor à busca. O texto é procurado na referência e no valor dos componentes e no nome das redes. `↑` e `↓` percorrem a lista, `Enter` seleciona e `Esc` cancela.

## 9. Mover, recolher e fechar os painéis

| Ação | Como |
|---|---|
| Mover | Arrastar pela barra de título |
| Mudar o tamanho | Arrastar o canto inferior direito |
| Recolher | Botão **–**, ou dois cliques na barra de título |
| Fechar | Botão **×**. Os botões **Dados** e **Camadas** da barra de cima reabrem |

A posição, o tamanho e o estado de cada painel ficam guardados. **Configurações > Devolver os painéis ao lugar de fábrica** desfaz as mudanças.

Selecionar um item reabre o painel **Dados**, caso ele esteja fechado.

## 10. Configurações

![Configurações](img/07-configuracoes.png)

| Opção | Efeito |
|---|---|
| Escala da interface | De 60 % a 200 % |
| Idioma | Português, inglês, alemão ou francês |
| Painéis | Devolve os painéis ao lugar de fábrica |

![Tela em alemão](img/20-de.png)

## 11. Atalhos

| Atalho | Ação |
|---|---|
| `Ctrl+O` | Abrir placa |
| `Ctrl+F` | Busca |
| `Esc` | Limpa a seleção, fecha a janela de configurações ou cancela a busca |
| `Ctrl` e `+`, `Ctrl` e `-`, `Ctrl` e `0` | Escala da interface |
| `Ctrl` e roda do mouse | Escala da interface |
| `+`, `-`, `Home`, setas | Zoom, folha inteira e movimento, com o esquema em foco |
| Setas, com a divisória em foco | Mudam a largura do esquema |

## 12. Mensagens e o que fazer

| Mensagem | Causa e solução |
|---|---|
| Esquema não encontrado ao lado da placa | Não há esquema com o mesmo nome na pasta. Use **Esquema** e **Abrir esquema** |
| O esquema … não corresponde a esta placa | Os componentes e pinos do esquema não coincidem com os da placa. Confira se é o arquivo do mesmo projeto e da mesma revisão |
| O esquema … é do KiCad 5 ou anterior | Abra o esquema no KiCad atual e salve |
| Os planos de cobre não estão preenchidos | O arquivo foi salvo sem o preenchimento. Preencha no programa de origem (no KiCad, tecla `B`) e salve |
| O Gerber contém só o desenho do cobre | Gerber não informa componentes nem redes. Abra o arquivo da placa, ou exporte em ODB++ ou IPC-2581 |
| N componentes sem modelo 3D | O projeto não indica modelo para esses componentes, ou o arquivo do modelo não foi encontrado. A forma mostrada é simplificada |
| Este computador não ofereceu aceleração 3D | O 3D fica indisponível. O esquema e os dados continuam funcionando. Atualize o driver de vídeo |
| O programa não respondeu | A tela perdeu o contato com o programa. Feche a janela e abra o BordAnalizer3D de novo |
| A tela abriu no navegador, e não em uma janela própria | O WebView2 não está presente neste Windows. O programa funciona pelo navegador. Para ter a janela própria, instale o [WebView2](https://developer.microsoft.com/microsoft-edge/webview2/) |

Se o programa não abrir, o arquivo `registro.txt` na pasta de dados traz o motivo.

## 13. Onde o programa guarda os dados

Pasta `%APPDATA%\BordAnalizer3D` (no Linux, `~/.config/BordAnalizer3D`):

| Arquivo | Conteúdo |
|---|---|
| `opcoes.json` | Idioma, escala, cor da máscara, divisória e painéis |
| `recentes.json` | As últimas 6 placas abertas |
| `esquemas.json` | O esquema escolhido à mão para cada placa |
| `pecas3d/` | Modelos 3D já convertidos, para abrir mais rápido na próxima vez |
| `registro.txt`, `registro-anterior.txt` | Mensagens da última e da penúltima abertura, com o tempo que cada placa levou para abrir |
| `navegador/` | Dados do WebView2 (memória temporária da tela) |

Nenhum arquivo é criado ou alterado na pasta do projeto.

## 14. Desempenho

A partir da versão 0.3 o programa abre as placas em cerca de um terço do tempo da versão 0.2 e usa bem menos memória. Nada muda na forma de usar.

### Quanto tempo leva

Medido em um computador de 2 núcleos, da leitura do arquivo até a placa pronta para a tela:

| Placa | Tempo | Memória |
|---|---|---|
| 2 camadas, 301 trilhas | 0,03 s | 16 MB |
| 4 camadas, 3 817 trilhas | 0,18 s | 54 MB |
| 8 camadas, 16 020 trilhas | 0,32 s | 60 MB |
| 10 camadas, 47 627 trilhas, arquivo de 85 MB | 1,3 s | 186 MB |

Com mais núcleos o tempo é menor, porque a leitura, a união do cobre e a preparação do 3D rodam em paralelo.

### Como ver o tempo no seu computador

Cada placa aberta deixa uma linha no arquivo `registro.txt` da pasta de dados:

```
[tela] placa aberta: 43 componentes, 2 camadas no 3D, esquema carregado; leitura 45 ms, cena 18 ms, tela 46 ms
```

| Trecho | O que mede |
|---|---|
| `leitura` | Ler o arquivo da placa e unir o cobre de cada rede |
| `cena` | Preparar o 3D: recortar os furos e dividir o cobre em triângulos |
| `tela` | Receber o 3D e entregar à placa de vídeo |

A linha anterior a essa, que começa por `[tela] GPU`, informa qual placa de vídeo está em uso.

### O que o programa faz sozinho

- **Componentes iguais são desenhados juntos.** Uma placa com milhares de componentes custa à placa de vídeo quase o mesmo que uma com dezenas.
- **O cobre das camadas internas só é desenhado quando pode ser visto.** Com as camadas juntas ele fica tapado. Ele aparece ao usar **Separar camadas**, ao desligar **Substrato** ou ao isolar uma camada.
- **A resolução baixa durante o movimento** quando o computador não consegue manter a imagem fluida, e volta ao normal quando a placa para.
- **Os modelos 3D entram depois da placa.** A placa aparece primeiro com os componentes em forma simplificada. Um modelo STEP é convertido na primeira vez e fica guardado em `pecas3d/` para as próximas.

### Se a imagem ficar pesada

1. Junte as camadas (**Separar camadas** em 0 %) e mantenha **Substrato** ligado: é a situação com menos cobre para desenhar.
2. Desligue **Componentes** no painel **Camadas** enquanto examina as trilhas.
3. Reduza a janela ou recolha o esquema: menos pixels para desenhar.
4. Confira no `registro.txt` qual placa de vídeo o programa está usando. Em computador com duas placas de vídeo, o Windows permite escolher a de alto desempenho para o programa em **Configurações > Sistema > Tela > Elementos gráficos**.
