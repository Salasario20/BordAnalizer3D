# BordAnalizer3D

[Português](README.md) · [English](README.en.md) · [Deutsch](README.de.md)

**Le schéma d'un côté, la carte en 3D de l'autre, couche par couche. Un clic d'un côté sélectionne le même élément de l'autre.**

![Composant U2 sélectionné dans le schéma, sur la carte en 3D et dans le panneau des données](docs/img/03-componente.png)

Les captures d'écran montrent le programme en portugais. L'interface existe aussi en français, en anglais et en allemand.

## Le problème

Comprendre une carte terminée demande en général deux fenêtres et beaucoup de patience :

- Le schéma dit **ce qui** est relié. La carte dit **où**. Retrouver sur la carte la résistance vue dans le schéma, ou l'inverse, c'est chercher une référence des yeux.
- Sur une carte à 4, 6 ou 8 couches, la piste entre dans un via et disparaît. Où est-elle passée ? Sur quelle couche interne ?
- Le projet vient d'un autre logiciel. Celui qui utilise KiCad reçoit un fichier Altium, et celui qui veut seulement **regarder** la carte n'a pas la licence du logiciel dans lequel elle a été faite.
- Ouvrir le projet dans le logiciel d'édition seulement pour consulter est risqué : un glissement involontaire, et le fichier a changé.

## Ce que fait le programme

Vous ouvrez le fichier de la carte. Le schéma du même projet est chargé en même temps.

| | |
|---|---|
| **Sélection croisée** | Cliquez sur un composant, une broche ou une piste, dans le schéma ou sur la carte. L'autre côté va jusqu'au même élément et le met en évidence. |
| **Couches** | Toutes les couches de cuivre apparaissent en 3D, y compris les couches internes. Chacune peut être activée, désactivée ou isolée. |
| **Écarter les couches** | Un curseur éloigne les couches les unes des autres. L'équipotentielle sélectionnée apparaît sur chaque couche, avec les vias qui la mènent de l'une à l'autre. |
| **Données de l'élément** | Un panneau flottant affiche les broches et les équipotentielles du composant, où va l'équipotentielle et les mesures du cuivre. |
| **Recherche** | `Ctrl+F` trouve un composant ou une équipotentielle par son nom ou sa valeur. |
| **Lecture seule** | Les fichiers de la carte et du schéma ne sont jamais modifiés. Le programme n'a aucune fonction d'édition, ni d'intelligence artificielle qui touche à la carte. |

Formats de carte : **KiCad**, **Altium**, **Eagle/Fusion**, **ODB++** et **IPC-2581**.
Formats de schéma : **KiCad 6 ou ultérieur**, **Altium** et **Eagle**.

### Une équipotentielle, sur toutes les couches

![Carte à 4 couches, couches écartées](docs/img/11-separadas.png)

### Une couche interne isolée, avec un clic sur le plan

![Couche interne In1.Cu isolée et plan GND sélectionné](docs/img/13-camada-interna.png)

Les images à 4 couches montrent la [bitaxeUltra](https://github.com/skot/bitaxe) de Skot, publiée sous CERN-OHL-S-2.0. Les autres montrent le Sniffer-CAN, une carte de l'auteur de ce dépôt.

## Un seul exécutable, en Rust

À partir de la version 0.2, tout le programme est écrit en Rust : les lecteurs des cinq formats de carte et des trois formats de schéma, l'union du cuivre, le lien entre schéma et carte, les données des panneaux, les langues et la fenêtre. Le résultat est **un exécutable d'environ 10 Mo**, sans Python et sans rien d'autre à installer.

| | Version 0.1 (Python) | Version 0.2 (Rust) | Version 0.3 (Rust, optimisée) |
|---|---|---|---|
| Programme d'installation | 173 Mo | 75 Mo, dont 70 Mo pour la bibliothèque de modèles 3D | 76 Mo |
| Programme, sans la bibliothèque 3D | environ 100 Mo, avec Python et Qt | 15 Mo | 10 Mo |
| Ouvrir une carte de 8 couches et 16 020 pistes et préparer la vue 3D | 3,4 s | 0,95 s | 0,32 s |
| Mémoire utilisée pour ouvrir cette carte | non mesurée | 314 Mo | 60 Mo |
| Appels de dessin par image, sur cette carte | non mesurés | 743 | 40 |

Temps mesurés sur le même ordinateur à 2 cœurs, avec la même carte (Jetson Nano Baseboard, un projet public d'Antmicro).

La version 0.3 garde l'écran et les fonctions et réduit le temps, la mémoire et le travail de la carte graphique. [How it works](docs/como-funciona.en.md#measured-times) montre d'où vient chaque gain (en anglais).

L'écran reste une page (HTML, CSS et [three.js](https://threejs.org)), affichée dans une fenêtre native par le composant de navigateur de Windows (WebView2). C'est le même montage que les applications faites avec Tauri. La page ne fait que dessiner : toute la lecture des fichiers et tous les calculs se font en Rust. [How it works](docs/como-funciona.en.md) explique chaque partie (en anglais).

## Installer sous Windows

1. Téléchargez `BordAnalizer3D-Setup-x.y.z.exe` sur la [page des versions](../../releases/latest).
2. Lancez le programme d'installation. Les droits d'administrateur ne sont pas nécessaires.
3. Windows peut avertir que l'éditeur est inconnu, car le programme d'installation n'est pas signé numériquement. Choisissez **Informations complémentaires** puis **Exécuter quand même**.

Le programme utilise WebView2, présent dans Windows 11 et dans les installations à jour de Windows 10. S'il est absent, l'écran s'ouvre dans le navigateur par défaut de l'ordinateur, avec les mêmes fonctions.

Si vous préférez ne pas installer, téléchargez le `.zip` sur la même page, extrayez-le et lancez `BordAnalizer3D.exe`.

## En une minute

1. **Ouvrir une carte** (ou faites glisser le fichier dans la fenêtre).
2. Cliquez sur un composant dans le schéma. La carte va jusqu'à lui et le panneau **Données** affiche ses broches.
3. Cliquez sur la ligne d'une broche. La broche est marquée des deux côtés. Cliquez sur le nom de l'équipotentielle pour la suivre.
4. Dans le panneau **Couches**, déplacez **Écarter les couches** et utilisez **Isoler** pour voir une couche seule.

Le [guide d'utilisation](docs/guia.fr.md) explique chaque partie de l'écran, avec des images.

## Documentation

| Document | Contenu |
|---|---|
| [Guide d'utilisation](docs/guia.fr.md) | L'écran, les panneaux, les couches, la recherche et les raccourcis. Aussi en [portugais](docs/guia.md), [anglais](docs/guia.en.md) et [allemand](docs/guia.de.md) |
| [How it works](docs/como-funciona.en.md) | Architecture, lien entre le schéma et la carte, dialogue entre la fenêtre et l'écran, temps mesurés et limites (en anglais et en [portugais](docs/como-funciona.md)) |
| [Development](docs/desenvolvimento.en.md) | Compiler, tester, assembler l'écran, comparer avec la version précédente et construire le programme d'installation (en anglais et en [portugais](docs/desenvolvimento.md)) |
| [Historique des versions](CHANGELOG.md) | Ce qui a changé dans chaque version (en portugais) |
| [Mentions de tiers](AVISOS-DE-TERCEIROS.md) | Licences des bibliothèques et des modèles 3D utilisés (en portugais) |

## Compiler à partir des sources

```sh
git clone https://github.com/Salasario20/BordAnalizer3D
cd BordAnalizer3D
cargo run --release -- testes/Sniffer-CAN.kicad_pcb
```

Il faut [Rust](https://rustup.rs). Sous Linux, également les bibliothèques de développement de GTK 3 et de WebKitGTK 4.1. Les détails sont dans [Development](docs/desenvolvimento.en.md).

## Limites

- Le programme montre et mesure. Il ne vérifie pas les règles de conception et ne calcule ni courant, ni température, ni impédance. Pour cela, il existe [Analisador de PCB](https://github.com/Salasario20/AnalisadorPCB), du même auteur.
- Le Gerber n'est pas accepté : il n'indique ni les composants ni les équipotentielles. Les fichiers boardview des ateliers de réparation (`.bdv`, `.fz`, `.cad`) ne sont pas lus non plus.
- Les vias borgnes et enterrés sont dessinés d'une face à l'autre dans la mise en évidence, car le modèle interne ne retient pas sur quelles couches chaque via commence et finit. Le cuivre de chaque couche est toujours celui du fichier.
- La hauteur des composants sans modèle 3D est approximative. Le programme indique combien de composants sont dans ce cas.
- Un schéma de KiCad 5 ou antérieur doit être enregistré de nouveau dans la version actuelle de KiCad.

## Langues

Portugais, anglais, allemand et français. La langue suit celle de Windows et peut être changée dans les **Paramètres**.

![Écran en français](docs/img/20-fr.png)

## Licence

[GPL-3.0](LICENSE). Les bibliothèques de tiers conservent leurs propres licences, indiquées dans [AVISOS-DE-TERCEIROS.md](AVISOS-DE-TERCEIROS.md).
