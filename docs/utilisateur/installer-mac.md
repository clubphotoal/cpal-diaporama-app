# Installer CPAL Diaporama sur Mac

Ce guide s'adresse aux membres du club. Il faut un Mac sous **macOS 11 ou plus récent**
(Apple Silicon ou Intel : c'est la même application).

Temps nécessaire : environ 5 minutes. Vous ne le faites qu'une seule fois.

## 1. Télécharger l'application

1. Ouvrez la [page de téléchargement de CPAL Diaporama](https://github.com/clubphotoal/cpal-diaporama-app/releases). Repérez la version la
   plus récente (la première en haut de la page), puis ouvrez sa section **Assets**.
2. Téléchargez le fichier qui se termine par **`-macOS.dmg`**.
3. Il se range dans votre dossier **Téléchargements**.

![Page des versions sur GitHub : le fichier « CPAL-Diaporama-…-macOS.dmg » est entouré en rouge](captures/mac-github-versions.png)

## 2. Glisser l'application dans Applications

1. Double-cliquez sur le fichier `.dmg`. Une fenêtre s'ouvre.
2. **Glissez l'icône « CPAL Diaporama » sur le dossier « Applications »**, dans la même fenêtre.
3. Attendez la fin de la copie, puis fermez la fenêtre.
4. Dans le Finder, cliquez sur le nom du disque « CPAL Diaporama » dans la colonne de gauche,
   puis sur le petit bouton d'éjection (▲) à côté. Vous pouvez ensuite jeter le fichier `.dmg`.

![Fenêtre du DMG : le dossier « Applications » et l'icône « CPAL Diaporama » côte à côte](captures/mac-dmg-glisser.png)

> **Important** : lancez toujours l'application depuis le dossier **Applications**, pas depuis
> le DMG ni depuis Téléchargements. Sinon macOS la déplace dans un endroit temporaire (c'est
> l'« App Translocation ») et l'application affiche un bandeau :
> *« Glissez CPAL Diaporama dans le dossier Applications, puis relancez-la. »*
> Faites simplement ce que dit le bandeau : fermez l'application, glissez-la dans Applications,
> puis ouvrez-la depuis Applications.

![Bandeau rouge en haut de la fenêtre : « Glissez CPAL Diaporama dans le dossier Applications, puis relancez-la. »](captures/mac-bandeau-applications.png)

## 3. Premier lancement : macOS demande une confirmation

L'application du club **n'est pas « signée » par Apple** : le club n'a pas de budget pour cela.
Elle est sûre, mais macOS se méfie de toute application qu'il ne connaît pas et le dit au
premier lancement. Il suffit de lui confirmer **une seule fois** que vous lui faites confiance.

Selon votre version de macOS, suivez l'un des deux chemins. Pas sûr de votre version ?
Menu Pomme  › **À propos de ce Mac**.

### macOS 13 (Ventura) et 14 (Sonoma)

1. Ouvrez le dossier **Applications**.
2. Faites un **clic droit** (ou Ctrl + clic) sur **CPAL Diaporama**, puis choisissez **Ouvrir**.
3. Une fenêtre vous prévient que l'éditeur ne peut pas être vérifié. Cliquez sur **Ouvrir**.

Si le bouton « Ouvrir » n'apparaît pas dans la fenêtre, passez à la méthode suivante.

### macOS 15 (Sequoia) et plus récent : Réglages Système

Depuis macOS 15, le clic droit ne suffit plus. Passez par les réglages :

1. Double-cliquez sur **CPAL Diaporama** dans Applications. macOS refuse de l'ouvrir et affiche
   « Élément « CPAL Diaporama » non ouvert ». Cliquez sur **OK**
   (**pas** sur « Placer dans la corbeille »).

   ![Fenêtre « Élément « CPAL Diaporama » non ouvert » avec les boutons « Placer dans la corbeille » et « OK »](captures/mac-non-ouvert.png)

2. Ouvrez le menu Pomme  › **Réglages Système**.
3. Dans la colonne de gauche, cliquez sur **Confidentialité et sécurité**.
4. Descendez jusqu'à la section **Sécurité**. Vous y voyez une phrase du genre
   *« L'élément CPAL Diaporama a été bloqué pour protéger votre Mac. »*
5. Cliquez sur **Ouvrir quand même**.

   ![Réglages Système, section Sécurité : « L'élément CPAL Diaporama a été bloqué pour protéger votre Mac » et le bouton « Ouvrir quand même »](captures/mac-reglages-ouvrir-quand-meme.png)

6. macOS demande une dernière confirmation. Cliquez de nouveau sur **Ouvrir quand même**
   (**pas** sur « Placer dans la corbeille »).

   ![Fenêtre « Ouvrir « CPAL Diaporama » ? » : une flèche montre le bouton « Ouvrir quand même »](captures/mac-ouvrir-quand-meme-confirmer.png)

7. Utilisez Touch ID, ou cliquez sur **Utiliser le mot de passe…** et tapez le mot de passe de
   votre Mac (celui de votre session).

   ![Demande de Touch ID ou du mot de passe administrateur](captures/mac-mot-de-passe.png)

Le bouton « Ouvrir quand même » reste affiché environ une heure après la tentative d'ouverture.
S'il a disparu, double-cliquez de nouveau sur l'application, puis revenez dans les réglages.

### Après cela

L'application s'ouvre normalement, et **s'ouvrira normalement toutes les fois suivantes**. Il
faudra recommencer cette étape seulement après l'installation d'une **nouvelle version**.

## 4. Les autorisations que macOS peut demander

Au moment où vous choisissez un dossier de photos ou d'enregistrement, macOS peut demander
« CPAL Diaporama voudrait accéder aux fichiers du dossier… » (Documents, Images, Bureau, disque
externe). Répondez **OK** : c'est nécessaire pour lire vos photos et écrire la vidéo.

## En cas de problème

- **« L'application est endommagée »** : le téléchargement s'est mal passé. Supprimez le `.dmg`
  et l'application, puis recommencez au point 1.
- **Le bouton « Ouvrir quand même » est absent** : double-cliquez d'abord sur l'application pour
  que macOS la signale, puis rouvrez les réglages.
- Toujours bloqué ? Écrivez au club en indiquant votre version de macOS (menu Pomme  ›
  À propos de ce Mac).

Suite : [Installer le paramètre d'export dans Lightroom](parametre-lightroom.md).
