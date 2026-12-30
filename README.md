# BordAnalizer3D

[English](README.en.md) · [Deutsch](README.de.md) · [Français](README.fr.md)

**O esquema de um lado, a placa em 3D do outro, camada por camada. O clique em um lado seleciona o mesmo item no outro.**

![Componente U2 selecionado no esquema, na placa em 3D e no painel de dados](docs/img/03-componente.png)

## O problema

Entender uma placa pronta costuma exigir duas janelas e muita paciência:

- O esquema diz **o que** está ligado. A placa diz **onde**. Achar na placa o resistor que está no esquema, ou o contrário, é procurar a referência com os olhos.
- Em placa de 4, 6 ou 8 camadas, a trilha entra em uma via e some. Para onde ela foi? Em qual camada interna?
- O projeto veio de outro programa. Quem usa KiCad recebe um Altium, e quem só precisa **olhar** a placa não tem a licença do programa em que ela foi feita.
- Abrir o projeto no programa de edição só para consultar é arriscado: um arrasto sem querer e o arquivo mudou.

## O que o programa faz

Você abre o arquivo da placa. O esquema do mesmo projeto é carregado junto.

| | |
|---|---|
| **Seleção cruzada** | Clique em um componente, pino ou trilha, no esquema ou na placa. O outro lado vai até o mesmo item e o destaca. |
| **Camadas** | Todas as camadas de cobre aparecem no 3D, inclusive as internas. Cada uma pode ser ligada, desligada ou isolada. |
| **Separar camadas** | Um controle afasta as camadas umas das outras. A rede selecionada aparece em cada camada, com as vias que a levam de uma para outra. |
| **Dados do item** | Um painel flutuante mostra os pinos e as redes do componente, para onde a rede vai e as medidas do cobre. |
| **Busca** | `Ctrl+F` encontra componente ou rede pelo nome ou pelo valor. |
| **Somente leitura** | Os arquivos da placa e do esquema nunca são alterados. Não há função de edição no programa, nem inteligência artificial que mexa na placa. |

Formatos de placa: **KiCad**, **Altium**, **Eagle/Fusion**, **ODB++** e **IPC-2581**.
Formatos de esquema: **KiCad 6 ou posterior**, **Altium** e **Eagle**.

### Uma rede, em todas as camadas

![Placa de 4 camadas com as camadas separadas](docs/img/11-separadas.png)

### Camada interna isolada, com clique no plano

![Camada interna In1.Cu isolada e o plano de GND selecionado](docs/img/13-camada-interna.png)

As imagens de 4 camadas mostram a [bitaxeUltra](https://github.com/skot/bitaxe), de Skot, publicada sob CERN-OHL-S-2.0. As demais mostram o Sniffer-CAN, placa do autor deste repositório.

## Um executável, em Rust

A partir da versão 0.2 o programa inteiro é escrito em Rust: os leitores dos cinco formatos de placa e dos três de esquema, a união do cobre, a ligação entre esquema e placa, os dados dos painéis, os idiomas e a janela. O resultado é **um executável de cerca de 10 MB**, sem Python e sem nada para instalar à parte.

| | Versão 0.1 (Python) | Versão 0.2 (Rust) | Versão 0.3 (Rust, otimizada) |
|---|---|---|---|
| Instalador | 173 MB | 75 MB, dos quais 70 MB são a biblioteca de modelos 3D | 76 MB |
| Programa, sem a biblioteca 3D | cerca de 100 MB, com o Python e o Qt | 15 MB | 10 MB |
| Abrir placa de 8 camadas e 16 020 trilhas e preparar o 3D | 3,4 s | 0,95 s | 0,32 s |
| Memória usada para abrir essa placa | não medida | 314 MB | 60 MB |
| Chamadas de desenho por quadro, nessa placa | não medidas | 743 | 40 |

Tempos medidos no mesmo computador de 2 núcleos, com a mesma placa (base do Jetson Nano, projeto público da Antmicro).

A versão 0.3 mantém a tela e as funções e reduz o tempo, a memória e o trabalho da placa de vídeo. [Como funciona](docs/como-funciona.md#tempos-medidos) mostra de onde veio cada ganho.

A tela continua sendo uma página (HTML, CSS e [three.js](https://threejs.org)), mostrada dentro de uma janela nativa pelo componente de navegador do próprio Windows (WebView2). É o mesmo arranjo dos programas feitos com Tauri. A página só desenha: toda leitura de arquivo e todo cálculo ficam no Rust. O documento [Como funciona](docs/como-funciona.md) explica cada parte.

## Instalar no Windows

1. Baixe `BordAnalizer3D-Setup-x.y.z.exe` na [página de versões](../../releases/latest).
2. Execute o instalador. Não é necessário ser administrador.
3. O Windows pode avisar que o editor é desconhecido, porque o instalador não tem assinatura digital. Selecione **Mais informações** e **Executar assim mesmo**.

O programa usa o WebView2, que já vem no Windows 11 e nas instalações atualizadas do Windows 10. Se ele não estiver presente, a tela abre no navegador padrão do computador, com as mesmas funções.

Quem prefere não instalar pode baixar o `.zip` da mesma página, extrair e executar `BordAnalizer3D.exe`.

## Usar em um minuto

1. **Abrir placa** (ou arraste o arquivo para a janela).
2. Clique em um componente no esquema. A placa vai até ele e o painel **Dados** mostra os pinos.
3. Clique em uma linha de pino. O pino é marcado nos dois lados. Clique no nome da rede para seguir a rede.
4. No painel **Camadas**, mova **Separar camadas** e use **Isolar** para ver uma camada sozinha.

O [guia de uso](docs/guia.md) explica cada parte da tela, com imagens.

## Documentação

| Documento | Conteúdo |
|---|---|
| [Guia de uso](docs/guia.md) | A tela, os painéis, as camadas, a busca e os atalhos. Também em [inglês](docs/guia.en.md), [alemão](docs/guia.de.md) e [francês](docs/guia.fr.md) |
| [Como funciona](docs/como-funciona.md) | Arquitetura, como o esquema é ligado à placa, como a janela conversa com a tela, tempos medidos e limites. Também em [inglês](docs/como-funciona.en.md) |
| [Desenvolvimento](docs/desenvolvimento.md) | Compilar, testar, gerar a tela, conferir contra a versão anterior e montar o instalador. Também em [inglês](docs/desenvolvimento.en.md) |
| [Histórico de versões](CHANGELOG.md) | O que mudou em cada versão |
| [Avisos de terceiros](AVISOS-DE-TERCEIROS.md) | Licenças das bibliotecas e dos modelos 3D usados |

## Compilar pelo código

```sh
git clone https://github.com/Salasario20/BordAnalizer3D
cd BordAnalizer3D
cargo run --release -- testes/Sniffer-CAN.kicad_pcb
```

É preciso ter o [Rust](https://rustup.rs). No Linux, também as bibliotecas de desenvolvimento do GTK 3 e do WebKitGTK 4.1. Os detalhes estão em [Desenvolvimento](docs/desenvolvimento.md).

## Limites

- O programa mostra e mede. Ele não verifica regras de projeto e não calcula corrente, temperatura nem impedância. Para isso existe o [Analisador de PCB](https://github.com/Salasario20/AnalisadorPCB), do mesmo autor.
- Gerber não é aceito: não informa componentes nem redes. Arquivos de boardview de assistência técnica (`.bdv`, `.fz`, `.cad`) também não são lidos.
- Vias cegas e enterradas são desenhadas de uma face à outra no destaque da rede, porque o modelo interno não guarda em que camadas cada via começa e termina. O cobre de cada camada é sempre o do arquivo.
- A altura dos componentes sem modelo 3D é aproximada. O programa avisa quantos componentes estão nessa condição.
- Esquema do KiCad 5 ou anterior precisa ser salvo no KiCad atual.

## Idiomas

Português, inglês, alemão e francês. O idioma segue o do Windows e pode ser trocado em **Configurações**.

![Tela em francês](docs/img/20-fr.png)

## Licença

[GPL-3.0](LICENSE). As bibliotecas de terceiros mantêm as próprias licenças, listadas em [AVISOS-DE-TERCEIROS.md](AVISOS-DE-TERCEIROS.md).
