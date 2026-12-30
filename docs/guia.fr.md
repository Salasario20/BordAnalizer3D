# Guide d'utilisation

[Retour au début](../README.fr.md) · [Português](guia.md) · [English](guia.en.md) · [Deutsch](guia.de.md)

Les captures d'écran montrent le programme en portugais. Les noms employés dans ce guide sont ceux de l'interface en français.

## Sommaire

1. [Ouvrir une carte](#1-ouvrir-une-carte)
2. [L'écran](#2-lécran)
3. [Sélectionner : composant, broche et équipotentielle](#3-sélectionner--composant-broche-et-équipotentielle)
4. [Le panneau Données](#4-le-panneau-données)
5. [Le panneau Couches](#5-le-panneau-couches)
6. [Le schéma](#6-le-schéma)
7. [La carte en 3D](#7-la-carte-en-3d)
8. [Recherche](#8-recherche)
9. [Déplacer, réduire et fermer les panneaux](#9-déplacer-réduire-et-fermer-les-panneaux)
10. [Paramètres](#10-paramètres)
11. [Raccourcis](#11-raccourcis)
12. [Messages et conduite à tenir](#12-messages-et-conduite-à-tenir)
13. [Où le programme conserve ses données](#13-où-le-programme-conserve-ses-données)
14. [Performances](#14-performances)

## 1. Ouvrir une carte

![Écran d'accueil](img/01-inicio.png)

Choisissez **Ouvrir une carte**, ou faites glisser le fichier dans la fenêtre. `Ctrl+O` fait la même chose.

| Logiciel d'origine | Fichier de la carte | Schéma lu en même temps |
|---|---|---|
| KiCad 6 ou ultérieur | `.kicad_pcb` ou `.kicad_pro` | `.kicad_sch`, avec les feuilles hiérarchiques |
| Altium | `.PcbDoc` ou `.PrjPcb` | Les `.SchDoc` du projet |
| Eagle et Fusion | `.brd` | `.sch` |
| ODB++ | `.tgz`, `.tar`, `.gz`, `.zip`, ou le dossier glissé dans la fenêtre | Le format ne contient pas de schéma |
| IPC-2581 | `.xml` ou `.cvg` | Le format ne contient pas de schéma |

Le schéma est cherché dans le dossier de la carte, sous le même nom. Si le nom est différent, utilisez **Ouvrir un schéma** : le choix est mémorisé pour cette carte.

Un schéma qui n'appartient pas à la carte est refusé. Le programme compare les composants et les broches des deux fichiers : lorsque la majorité ne correspond pas, le schéma n'est pas chargé et le message en donne la raison.

Les fichiers sont ouverts **en lecture seule**. Lorsque la carte ou le schéma est enregistré de nouveau dans le logiciel d'origine, l'écran se met à jour tout seul et conserve la position de la caméra.

## 2. L'écran

![Carte ouverte, le schéma à gauche et la vue 3D à droite](img/02-aberta.png)

| Partie | Rôle |
|---|---|
| **Schéma** (à gauche) | Dessin du schéma, avec zoom et déplacement |
| **Carte en 3D** (à droite) | La carte, avec ses couches, ses composants et sa sérigraphie |
| **Données** (panneau flottant) | Données de l'élément sélectionné |
| **Couches** (panneau flottant) | Couches de cuivre et options d'affichage |
| **Barre du haut** | Recherche, boutons qui affichent ou masquent le schéma et les panneaux, paramètres et **Ouvrir une carte** |

Le séparateur entre le schéma et la carte peut être déplacé. Un double-clic partage la fenêtre en deux.

Lorsque la carte n'a pas de schéma, la vue 3D occupe toute la fenêtre. Le bouton **Schéma** affiche la zone du schéma, où se trouve le bouton **Ouvrir un schéma**.

## 3. Sélectionner : composant, broche et équipotentielle

La sélection vaut pour les deux côtés. Le côté où vous avez cliqué ne bouge pas. L'autre côté va jusqu'à l'élément.

| Où cliquer | Ce qui est sélectionné |
|---|---|
| Corps ou référence d'un composant dans le schéma | Le composant |
| Fil, étiquette ou broche dans le schéma | L'équipotentielle |
| Composant sur la carte | Le composant |
| Piste, pastille, via ou plan sur la carte | L'équipotentielle. Le panneau indique ce qui se trouve au point cliqué et sur quelle couche |
| Ligne d'une broche dans le panneau **Données** | La broche, marquée des deux côtés |
| Zone vide, ou `Échap` | Efface la sélection |

![Composant sélectionné](img/03-componente.png)

Lorsqu'un élément est sélectionné, les autres composants de la carte deviennent translucides, pour laisser voir le cuivre.

## 4. Le panneau Données

### Sans sélection

Affiche les dimensions de la carte, l'épaisseur, les couches de cuivre, le nombre de composants et d'équipotentielles, et les avertissements de lecture du fichier.

### Composant

- Type, boîtier, description, face, position et rotation. La position est celle affichée dans le logiciel d'origine.
- **Broches** : numéro, nom et équipotentielle de chaque broche. Le nom vient du fichier de la carte ou, lorsque la carte ne l'indique pas, du symbole dans le schéma.

![Broche sélectionnée dans le panneau, marquée dans le schéma et sur la carte](img/04-pino.png)

Cliquez sur la **ligne** de la broche pour la marquer dans le schéma et sur la carte. Cliquez sur le **nom de l'équipotentielle** pour la sélectionner.

### Équipotentielle

![Équipotentielle d'alimentation sélectionnée](img/05-rede.png)

| Champ | Signification |
|---|---|
| Étiquette | **GND**, **Alimentation** ou **Signal**. Pour une alimentation, la tension indiquée est celle du nom de l'équipotentielle |
| Point sélectionné sur la carte | Apparaît lorsque la sélection vient d'un clic sur la carte : broche, via, piste avec sa largeur, ou plan de cuivre, et la couche |
| Broches reliées | Nombre de broches de composants sur l'équipotentielle |
| Longueur des pistes | Somme des longueurs de tous les segments de piste de l'équipotentielle |
| Largeurs des pistes | Toutes les largeurs utilisées |
| Vias | Nombre de vias de l'équipotentielle |
| Cuivre par couche | Pour chaque couche : nombre et longueur des pistes, largeurs, et surface des plans de cuivre |
| Où va l'équipotentielle | Chaque composant relié, avec ses broches. Un clic ouvre le composant |

Le bouton **←** revient à l'élément précédent. L'historique garde les 40 derniers éléments.

## 5. Le panneau Couches

![Couches écartées sur une carte à 4 couches](img/11-separadas.png)

| Commande | Effet |
|---|---|
| **Écarter les couches** | Éloigne les couches les unes des autres. À 0 %, la carte est assemblée, à son épaisseur réelle |
| Case de chaque couche | Affiche ou masque le cuivre de cette couche et sa feuille isolante |
| **Isoler** | Affiche uniquement cette couche. Un second clic les affiche toutes |
| **Tout afficher** | Active toutes les couches |
| **Composants** | Corps des composants |
| **Références** | Noms au-dessus des composants |
| **Sérigraphie** | Dessin et texte de la sérigraphie |
| **Vernis épargne** | Désactivé, il laisse voir le cuivre nu des faces et le substrat |
| **Substrat** | Désactivé, il ne laisse que le cuivre |
| **Une couleur par couche** | Peint chaque couche avec la couleur de la légende |
| **Couleur du vernis** | Bleu, vert, noir, rouge ou blanc |

La position de chaque couche dans l'épaisseur de la carte vient de l'empilage du fichier. Lorsque le fichier n'indique pas l'empilage, les couches sont réparties également.

Masquer la couche du dessus masque aussi ce qui s'y trouve : composants, sérigraphie et pastilles de cette face. Il en va de même pour la couche du dessous.

### Suivre une équipotentielle entre les couches

1. Sélectionnez l'équipotentielle.
2. Déplacez **Écarter les couches**.

L'équipotentielle apparaît sur chaque couche avec la couleur de la couche. Ses vias apparaissent comme des cylindres d'une face à l'autre.

![Cuivre nu avec GND mis en évidence sur toutes les couches](img/14-cobre-nu.png)

### Voir une couche interne

Choisissez **Isoler** sur la couche, puis **Dessus**. Le clic sur le cuivre fonctionne comme sur les faces.

![Couche interne isolée](img/13-camada-interna.png)

![Une couleur par couche](img/12-uma-cor-por-camada.png)

## 6. Le schéma

| Action | Comment |
|---|---|
| Déplacer | Faire glisser |
| Zoom | Molette de la souris, ou `+` et `-` lorsque le schéma a le focus |
| Feuille entière | **Cadrer**, ou `Début` |
| Changer de feuille | Liste à côté du nom du fichier. Le point **●** indique les feuilles qui contiennent la sélection |
| Entrer dans une feuille hiérarchique | Cliquer sur le rectangle de la feuille |

Lorsque la sélection vient de la carte, le schéma passe à la feuille où se trouve l'élément et le cadre.

## 7. La carte en 3D

| Action | Comment |
|---|---|
| Tourner | Faire glisser avec le bouton gauche |
| Déplacer | Faire glisser avec le bouton droit |
| Zoom | Molette de la souris |
| Vues prêtes | **3D**, **Dessus**, **Dessous** |

Les composants apparaissent avec leur modèle 3D KiCad lorsque le projet en indique un. Les modèles viennent du dossier du projet, de KiCad s'il est installé ou de la bibliothèque fournie avec le programme. Un composant sans modèle apparaît sous une forme simplifiée, et leur nombre est indiqué dans le coin inférieur.

Lorsque des panneaux sont ouverts au-dessus de la carte, l'image est centrée dans la bande libre entre eux.

## 8. Recherche

![Recherche de « can »](img/06-busca.png)

`Ctrl+F` place le curseur dans la recherche. Le texte est cherché dans la référence et la valeur des composants et dans le nom des équipotentielles. `↑` et `↓` parcourent la liste, `Entrée` sélectionne et `Échap` annule.

## 9. Déplacer, réduire et fermer les panneaux

| Action | Comment |
|---|---|
| Déplacer | Faire glisser par la barre de titre |
| Changer la taille | Faire glisser le coin inférieur droit |
| Réduire | Bouton **–**, ou double-clic sur la barre de titre |
| Fermer | Bouton **×**. Les boutons **Données** et **Couches** de la barre du haut les rouvrent |

La position, la taille et l'état de chaque panneau sont mémorisés. **Paramètres > Remettre les panneaux à leur place d'origine** annule les changements.

Sélectionner un élément rouvre le panneau **Données** s'il est fermé.

## 10. Paramètres

![Paramètres](img/07-configuracoes.png)

| Option | Effet |
|---|---|
| Échelle de l'interface | De 60 % à 200 % |
| Langue | Portugais, anglais, allemand ou français |
| Panneaux | Remet les panneaux à leur place d'origine |

![Écran en français](img/20-fr.png)

## 11. Raccourcis

| Raccourci | Action |
|---|---|
| `Ctrl+O` | Ouvrir une carte |
| `Ctrl+F` | Recherche |
| `Échap` | Efface la sélection, ferme la fenêtre des paramètres ou annule la recherche |
| `Ctrl` et `+`, `Ctrl` et `-`, `Ctrl` et `0` | Échelle de l'interface |
| `Ctrl` et molette de la souris | Échelle de l'interface |
| `+`, `-`, `Début`, flèches | Zoom, feuille entière et déplacement, lorsque le schéma a le focus |
| Flèches, lorsque le séparateur a le focus | Changent la largeur du schéma |

## 12. Messages et conduite à tenir

| Message | Cause et solution |
|---|---|
| Schéma introuvable à côté de la carte | Il n'y a pas de schéma du même nom dans le dossier. Utilisez **Schéma** puis **Ouvrir un schéma** |
| Le schéma … ne correspond pas à cette carte | Les composants et les broches du schéma ne coïncident pas avec ceux de la carte. Vérifiez qu'il s'agit du fichier du même projet et de la même révision |
| Le schéma … provient de KiCad 5 ou d'une version antérieure | Ouvrez le schéma dans la version actuelle de KiCad et enregistrez-le |
| Les plans de cuivre ne sont pas remplis | Le fichier a été enregistré sans le remplissage. Remplissez dans le logiciel d'origine (dans KiCad, touche `B`) et enregistrez |
| Le Gerber ne contient que le dessin du cuivre | Le Gerber n'indique ni les composants ni les équipotentielles. Ouvrez le fichier de la carte, ou exportez en ODB++ ou IPC-2581 |
| N composants sans modèle 3D | Le projet n'indique pas de modèle pour ces composants, ou le fichier du modèle est introuvable. La forme affichée est simplifiée |
| Cet ordinateur n'a pas fourni d'accélération 3D | La vue 3D est indisponible. Le schéma et les données continuent de fonctionner. Mettez à jour le pilote graphique |
| Le programme n'a pas répondu | L'écran a perdu le contact avec le programme. Fermez la fenêtre et ouvrez de nouveau BordAnalizer3D |
| L'écran s'est ouvert dans le navigateur, et non dans sa propre fenêtre | WebView2 est absent de ce Windows. Le programme fonctionne par le navigateur. Pour avoir sa propre fenêtre, installez [WebView2](https://developer.microsoft.com/microsoft-edge/webview2/) |

Si le programme ne s'ouvre pas, le fichier `registro.txt` du dossier de données en donne la raison.

## 13. Où le programme conserve ses données

Dossier `%APPDATA%\BordAnalizer3D` (sous Linux, `~/.config/BordAnalizer3D`) :

| Fichier | Contenu |
|---|---|
| `opcoes.json` | Langue, échelle, couleur du vernis, séparateur et panneaux |
| `recentes.json` | Les 6 dernières cartes ouvertes |
| `esquemas.json` | Le schéma choisi à la main pour chaque carte |
| `pecas3d/` | Modèles 3D déjà convertis, pour ouvrir plus vite la fois suivante |
| `registro.txt`, `registro-anterior.txt` | Messages de la dernière et de l'avant-dernière ouverture, avec le temps d'ouverture de chaque carte |
| `navegador/` | Données de WebView2 (mémoire temporaire de l'écran) |

Aucun fichier n'est créé ni modifié dans le dossier du projet.

## 14. Performances

À partir de la version 0.3, le programme ouvre les cartes en un tiers environ du temps de la version 0.2 et utilise bien moins de mémoire. Rien ne change dans l'utilisation.

### Combien de temps cela prend

Mesuré sur un ordinateur à 2 cœurs, de la lecture du fichier jusqu'à la carte prête pour l'écran :

| Carte | Temps | Mémoire |
|---|---|---|
| 2 couches, 301 pistes | 0,03 s | 16 Mo |
| 4 couches, 3 817 pistes | 0,18 s | 54 Mo |
| 8 couches, 16 020 pistes | 0,32 s | 60 Mo |
| 10 couches, 47 627 pistes, fichier de 85 Mo | 1,3 s | 186 Mo |

Avec plus de cœurs, le temps est plus court, car la lecture, l'union du cuivre et la préparation de la 3D s'exécutent en parallèle.

### Voir le temps sur votre ordinateur

Chaque carte ouverte laisse une ligne dans le fichier `registro.txt` du dossier de données. La ligne est écrite en portugais :

```
[tela] placa aberta: 43 componentes, 2 camadas no 3D, esquema carregado; leitura 45 ms, cena 18 ms, tela 46 ms
```

| Partie | Ce qu'elle mesure |
|---|---|
| `leitura` | Lire le fichier de la carte et unir le cuivre de chaque équipotentielle |
| `cena` | Préparer la 3D : découper les trous et diviser le cuivre en triangles |
| `tela` | Recevoir la 3D et la remettre à la carte graphique |

La ligne précédente, qui commence par `[tela] GPU`, indique la carte graphique utilisée.

### Ce que le programme fait de lui-même

- **Les composants identiques sont dessinés ensemble.** Une carte de plusieurs milliers de composants coûte à la carte graphique presque autant qu'une carte de quelques dizaines.
- **Le cuivre des couches internes n'est dessiné que lorsqu'il peut être vu.** Couches réunies, il est masqué. Il apparaît avec **Écarter les couches**, en désactivant **Substrat** ou en isolant une couche.
- **La résolution baisse pendant le mouvement** quand l'ordinateur ne peut pas garder l'image fluide, et revient à la normale quand la carte s'arrête.
- **Les modèles 3D arrivent après la carte.** La carte apparaît d'abord avec les composants en forme simplifiée. Un modèle STEP est converti la première fois et conservé dans `pecas3d/` pour les suivantes.

### Si l'image devient lourde

1. Réunissez les couches (**Écarter les couches** à 0 %) et gardez **Substrat** activé : c'est la situation où il y a le moins de cuivre à dessiner.
2. Désactivez **Composants** dans le panneau **Couches** pendant l'examen des pistes.
3. Réduisez la fenêtre ou repliez le schéma : moins de pixels à dessiner.
4. Vérifiez dans `registro.txt` quelle carte graphique le programme utilise. Sur un ordinateur à deux cartes graphiques, Windows permet de choisir la plus performante pour le programme dans **Paramètres > Système > Écran > Graphiques**.
