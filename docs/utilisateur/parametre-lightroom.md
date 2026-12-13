# Installer le paramètre d'export dans Lightroom Classic

CPAL Diaporama a besoin que vos photos soient exportées d'une certaine façon (format, taille,
numérotation, titre et auteur conservés…). Pour vous éviter de régler tout cela à chaque fois,
le club fournit un **paramètre d'export prédéfini** appelé « **CPAL Diaporama** ». Il s'installe
**une seule fois**.

Il y a deux façons de l'installer. Essayez d'abord la première.

## Méthode 1 (recommandée) : par l'application

1. Ouvrez **CPAL Diaporama**. L'écran d'accueil propose le bouton
   **Installer le paramètre d'export Lightroom**.
2. Cliquez dessus. Le titre du cadre devient « **Le paramètre d'export est installé (version 1.0)** »
   et un message vous rappelle de redémarrer Lightroom.
3. **Fermez puis rouvrez Lightroom Classic** (il ne lit les nouveaux paramètres qu'au démarrage).
4. Dans Lightroom, ouvrez le menu **Fichier › Exporter avec les paramètres prédéfinis**.
   Vous devez voir **CPAL Diaporama** dans la liste.

![Écran d'accueil de CPAL Diaporama : le bouton « Installer le paramètre d'export Lightroom » en haut](captures/app-accueil.png)

![Lightroom : menu Fichier › Exporter avec les paramètres prédéfinis, « CPAL Diaporama » en bas de la liste](captures/lr-menu-parametre-predefini.png)

Si l'accueil indique plus tard **« Une nouvelle version du paramètre est disponible »**,
cliquez sur **Mettre à jour le paramètre d'export**, puis redémarrez Lightroom.

## Méthode 2 : à la main (si la méthode 1 ne marche pas)

Cette méthode sert aussi si l'application écrit « Lightroom Classic n'a pas été trouvé sur cet
ordinateur », ou si vous avez choisi, dans Lightroom, de stocker les paramètres
prédéfinis avec le catalogue.

### a) Récupérer le fichier

- Dans l'application : cliquez sur **Enregistrer le fichier du paramètre…** et choisissez un
  dossier (le Bureau, par exemple). Le fichier s'appelle **CPAL Diaporama.lrtemplate**.

  ![Fenêtre « Enregistrer le fichier du paramètre » de CPAL Diaporama, bouton « Enregistrer le fichier… »](captures/app-enregistrer-parametre.png)

- Ou, sans l'application, ouvrez la [page de téléchargement](https://github.com/clubphotoal/cpal-diaporama-app/releases), repérez la version la plus récente (la
  première en haut de la page) et ouvrez sa section **Assets**. Téléchargez-y
  `CPAL-Diaporama.lrtemplate`, puis renommez-le **CPAL Diaporama.lrtemplate** (avec une
  espace, sans tiret).

![Le fichier « CPAL Diaporama.lrtemplate » dans le dossier Téléchargements](captures/lr-fichier-parametre-enregistre.png)

### b) L'importer dans Lightroom (marche sur Mac et sur Windows)

1. Dans Lightroom Classic : **Fichier › Exporter…**
2. Dans la colonne de gauche de la fenêtre d'exportation, faites un **clic droit** sur
   **Paramètres prédéfinis de l'utilisateur**, puis choisissez **Importer…**
3. Choisissez le fichier **CPAL Diaporama.lrtemplate**.
4. Le paramètre « CPAL Diaporama » apparaît sous « Paramètres prédéfinis de l'utilisateur ».
   Fermez la fenêtre (bouton **Annuler** : ne lancez pas d'export maintenant).

![Fenêtre d'export de Lightroom : clic droit sur « Paramètres prédéfinis de l'utilisateur », l'entrée « Importer… » est entourée](captures/lr-importer-parametre.png)

### c) Ou le copier au bon endroit (pour les habitués)

Copiez **CPAL Diaporama.lrtemplate** dans le dossier suivant, puis redémarrez Lightroom :

| Système | Dossier |
|---|---|
| **Mac** | `~/Library/Application Support/Adobe/Lightroom/Export Presets/User Presets/` |
| **Windows** | `%APPDATA%\Adobe\Lightroom\Export Presets\User Presets\` |

- **Sur Mac**, le dossier « Bibliothèque » (`Library`) est caché. Dans le Finder, ouvrez le
  menu **Aller › Aller au dossier…**, collez
  `~/Library/Application Support/Adobe/Lightroom/Export Presets/User Presets/` et validez.
- **Sur Windows**, collez `%APPDATA%\Adobe\Lightroom\Export Presets\User Presets\` dans la barre
  d'adresse de l'Explorateur de fichiers, puis appuyez sur Entrée.

Le même fichier sert sur Mac et sur Windows.

## Vérifier que ça marche

Menu **Fichier › Exporter avec les paramètres prédéfinis** : « CPAL Diaporama » doit s'y trouver.
Si ce n'est pas le cas : avez-vous bien **redémarré Lightroom** ? Sinon, utilisez la méthode 2.

Suite : [Exporter une collection et créer la vidéo](exporter-et-creer.md).
