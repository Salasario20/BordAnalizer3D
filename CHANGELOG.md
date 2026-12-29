# Histórico de versões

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
