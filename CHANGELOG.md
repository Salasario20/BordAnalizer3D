# Histórico de versões

## 0.3.0 - 30/12/2026

Versão de otimização. A tela e as funções são as mesmas da 0.2; o programa abre as placas mais rápido, usa menos memória e exige menos da placa de vídeo.

### O que muda para quem usa

- **Abertura mais rápida.** Placa de 8 camadas com 16 020 trilhas: 0,32 s para ler o arquivo, unir o cobre e preparar o 3D, contra 0,95 s na versão 0.2. Placa de 10 camadas com arquivo de 85 MB: 1,3 s, contra 4,1 s. Medido no mesmo computador de 2 núcleos; com mais núcleos o tempo cai mais, porque a leitura, a união e a cena rodam em paralelo.
- **Menos memória.** A placa de 8 camadas abre com 60 MB, contra 314 MB. A de 10 camadas, com 186 MB, contra 958 MB.
- **3D mais leve.** O número de chamadas de desenho por quadro caiu de centenas ou milhares para cerca de 40, qualquer que seja o número de componentes. Com a placa fechada, o cobre das camadas internas não é desenhado. A tela monta o 3D em um décimo do tempo.
- **Executável de 10 MB**, contra 15 MB. O instalador passou de 75 MB para 76 MB: os arquivos da tela já vão comprimidos dentro do executável, e o instalador não consegue comprimi-los de novo.
- O arquivo `registro.txt` passa a trazer o tempo de cada abertura: leitura, cena e tela.

### Por dentro

- Leitor do KiCad: os textos apontam para o arquivo lido, sem cópia; cada `(xy x y)` é guardado como dois números; os identificadores `uuid` e `tstamp` são descartados na leitura. Do primeiro nível do arquivo só os itens pequenos ficam lidos; trilhas, arcos, vias, planos e componentes são lidos em paralelo na hora de usar.
- Cada componente do KiCad é montado numa tarefa independente e depois posto na placa na ordem do arquivo. A busca de referência repetida deixou de percorrer a lista inteira a cada componente.
- União do cobre: cada par camada e rede monta as próprias formas e faz a união numa tarefa do `rayon`. Antes, a divisão da lista ordenada por tamanho deixava quase todo o trabalho numa linha de execução.
- Cena: só os furos que tocam uma área entram no recorte dela. O recorte, a simplificação e a triangulação rodam em paralelo.
- A triangulação passou da tela (JavaScript) para o Rust, com a biblioteca `earcut`. A cena vai para a tela num arquivo binário, com as posições e os índices prontos para a placa de vídeo, e a tela cria vistas sobre ele sem copiar.
- Tela: componentes em lotes instanciados (três formas para os componentes sem modelo; até duas malhas por modelo 3D, com a cor em cada vértice), nomes dos componentes numa imagem só por placa, uma malha de folha isolante para todas as camadas, serigrafia numa malha por face.
- Os blocos preparados para a tela ficam na memória e saem dela ao serem entregues. Não há mais arquivo temporário para a cena e para o esquema.
- Os arquivos da tela ficam em gzip dentro do executável e são entregues comprimidos. A dependência `include_dir` saiu.
- Modo novo de linha de comando: `--tempos ARQUIVO` mostra o tempo de cada etapa, o pico de memória e a diferença de área entre os triângulos e o contorno.

### Conferência

- As 211 placas de teste (KiCad, Altium, Eagle, ODB++ e IPC-2581) dão resultado idêntico ao da versão 0.2 em leitura, resumo, modelos 3D, esquema e lista de trilhas. Na cena, 121 placas têm diferença só na simplificação do contorno: mesmas redes, mesmo número de polígonos e de pontos, e área de cada rede até 1,5 % diferente em formas de cerca de 1 mm².
- A área dos triângulos confere com a área do contorno em todas as placas: maior diferença relativa de 0,012 %.
- Capturas de tela da versão 0.2 e da 0.3, na mesma posição de câmera, diferem em menos de 0,3 % dos pixels.
- O tempo de cada quadro não foi medido em placa de vídeo real: os testes rodam com desenho 3D por software.

## 0.2.0 - 29/12/2026

O programa foi reescrito em Rust. A tela e as funções são as mesmas da versão 0.1; mudou o que há por trás dela.

### O que muda para quem usa

- **Um executável de 15 MB**, sem Python e sem Qt. O instalador caiu de 173 MB para 75 MB, e 70 MB deles são a biblioteca de modelos 3D do KiCad.
- **Abertura mais rápida.** Placa de 8 camadas com 16 020 trilhas: 1,3 s para ler o arquivo, unir o cobre e preparar o 3D. Na versão 0.1 eram 3,4 s no mesmo computador.
- **Francês**, além de português, inglês e alemão, na tela, nas mensagens e no instalador.
- A opção **Modo de vídeo** deixou de existir: ela contornava um defeito do Qt, que não é mais usado.
- Se o componente de janela do Windows (WebView2) não estiver presente, a tela abre no navegador padrão, com as mesmas funções.

### Por dentro

- Leitores de placa (KiCad, Altium, Eagle e Fusion, ODB++ e IPC-2581) e de esquema (KiCad, Altium e Eagle) em Rust.
- União do cobre por camada e rede com a biblioteca `i_overlay`, em paralelo.
- A janela é nativa (`tao` e `wry`). A tela continua sendo HTML, CSS e three.js, e conversa com o programa por HTTP no próprio computador, com uma chave nova a cada abertura.
- Os modos `--servidor` e `--autoteste` e os modos de conferência (`--despejar`, `--cena`, `--esquema`, `--peca`, `--rede`, `--resumo`, `--modelos`) permitem testar tudo sem janela.
- 37 testes automáticos em Rust e um teste da tela inteira em um navegador sem monitor.

### Conferência contra a versão 0.1

Cada parte foi comparada com a versão em Python, arquivo por arquivo, antes de substituí-la:

| O que foi comparado | Arquivos | Resultado |
|---|---|---|
| Leitura da placa e área de cobre por camada e rede | 18 KiCad e IPC-2581, 9 Eagle, 4 Altium, 6 ODB++ | Iguais |
| Esquema ligado à placa | 21 projetos com esquema | Iguais. Em um projeto, 9 medidas diferem em 0,01 mm por arredondamento |
| Cena 3D | 28 placas | Iguais em 24. Em 4, a área de cobre ou de serigrafia difere em até 1 %, pela simplificação do contorno |
| Modelos 3D escolhidos para cada componente | 28 placas | Iguais |
| Dados de componente e de rede, com cliques | 116 casos em 6 placas | Iguais |

Arquivos cortados ou corrompidos são recusados com mensagem nas duas versões. Em alguns deles a mensagem é diferente.

### Diferenças conhecidas

- A escala da interface guardada com valor fora da faixa passa a ser ajustada para o limite mais próximo (60 % ou 200 %). Antes voltava a 100 %.

## 0.1.0 - 29/12/2026

Primeira versão, em Python com Qt.

### Tela

- Esquema à esquerda e placa em 3D à direita, com divisória ajustável.
- Seleção cruzada de componente, pino e rede entre o esquema e a placa.
- Painéis flutuantes **Dados** e **Camadas**, que podem ser movidos, redimensionados, recolhidos e fechados. O programa guarda como cada painel foi deixado.
- Busca de componente ou rede por referência, valor ou nome (`Ctrl+F`).
- Português, inglês e alemão.

### Placa em 3D

- Todas as camadas de cobre, inclusive as internas, na profundidade indicada pelo empilhamento do arquivo.
- Controle **Separar camadas**, e opções para mostrar, ocultar ou isolar cada camada.
- Opções de exibição: componentes, referências, serigrafia, máscara de solda, substrato e uma cor por camada.
- Rede selecionada destacada em cada camada com a cor da camada, com as vias da rede.
- Clique em trilha, pad, via ou plano de qualquer camada visível.
- Modelos 3D do KiCad para os componentes.

### Dados

- Componente: tipo, encapsulamento, descrição, face, posição, rotação e a lista de pinos com nome e rede.
- Rede: papel (GND, alimentação ou sinal), pinos ligados, comprimento e larguras das trilhas, vias, cobre por camada e os componentes ligados.
- Ponto clicado na placa: pino, via, trilha com a largura ou plano, e a camada.

### Arquivos

- Placa: KiCad, Altium, Eagle e Fusion, ODB++ e IPC-2581.
- Esquema: KiCad 6 ou posterior, Altium e Eagle.
- Os arquivos são abertos somente para leitura. A tela é atualizada quando o arquivo é salvo de novo no programa de origem.

### Origem do código

Os leitores de arquivo, o desenho do esquema e a base do 3D vêm do [Analisador de PCB](https://github.com/Salasario20/AnalisadorPCB), do mesmo autor. As mensagens dos leitores foram reescritas em linguagem técnica e impessoal.
