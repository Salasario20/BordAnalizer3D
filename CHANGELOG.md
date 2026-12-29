# Histórico de versões

## 0.1.0 - 29/12/2026

Primeira versão.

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
