# Exporter une collection et créer la vidéo

Vous avez déjà installé [l'application](installer-mac.md) (ou [sous Windows](installer-windows.md))
et [le paramètre d'export](parametre-lightroom.md). Voici le geste complet, de Lightroom à la
vidéo terminée. Comptez quelques minutes d'export, puis quelques minutes de création selon la
longueur de la musique.

## Partie 1 : exporter dans Lightroom Classic

1. Dans le panneau **Collections**, cliquez sur la collection que vous voulez mettre en vidéo.
2. Mettez les photos **dans l'ordre voulu** dans la grille : la vidéo suivra cet ordre
   (vous pourrez encore le modifier dans l'application).
3. **Sélectionnez toutes les photos** : **Ctrl + A** sur Windows, **Cmd + A** sur Mac.
4. Menu **Fichier › Exporter avec les paramètres prédéfinis › CPAL Diaporama**.

![Lightroom : la collection « Mont Bélair » (20 photos) sélectionnée dans le panneau Collections ; ses photos, floutées, dans la grille](captures/lr-collection-selectionnee.png)

![Menu Fichier › Exporter avec les paramètres prédéfinis › CPAL Diaporama](captures/lr-menu-parametre-predefini.png)

5. Lightroom demande **où enregistrer** les photos. Placez-vous à l'endroit voulu (par exemple
   *Images*), cliquez sur **Nouveau dossier**, donnez-lui un nom (par exemple
   *Sortie d'automne*), puis cliquez sur **Ouvrir** (**Sélectionner un dossier** sur Windows).
   - Un dossier **par diaporama** : ne réutilisez pas un dossier déjà rempli.
   - Si Lightroom vous demande quoi faire de fichiers existants, c'est que le dossier n'est pas
     vide : annulez et créez-en un nouveau.
6. Attendez la fin de l'export (la barre de progression de Lightroom disparaît).
   **Ne touchez pas au dossier** pendant ce temps.

![Fenêtre de choix du dossier : le bouton « Nouveau dossier » en bas à gauche, « Ouvrir » en bas à droite](captures/lr-export-dossier-destination.png)

Vous pouvez laisser Lightroom ouvert pendant la suite.

## Partie 2 : créer la vidéo dans CPAL Diaporama

1. Ouvrez **CPAL Diaporama**. Cliquez sur **Nouveau diaporama**.
2. **Carte 1, Dossier d'images** : cliquez sur **Choisir le dossier d'images…** (ou glissez le
   dossier exporté sur la fenêtre) et choisissez le dossier que Lightroom vient de remplir.
   L'application affiche le nombre de photos trouvées. Vérifiez qu'il correspond à votre
   collection.

![Carte « Dossier d'images » : le dossier choisi et « 42 photos » en vert](captures/app-carte-dossier.png)

3. **Carte 2, Photos** : regardez les photos et leurs titres. Vous pouvez :
   - changer l'ordre (glisser-déposer, ou trier par date de prise de vue, nom ou au hasard) ;
   - corriger ou ajouter un titre sous une photo ; le filtre **Sans titre** les rassemble ;
   - retirer une photo du diaporama (le fichier n'est pas supprimé) ;
   - cliquer sur **Suggérer les titres manquants** : voir « Titres suggérés » ci-dessous.
4. **Carte 3, Musique** : cliquez sur **Choisir une musique…** et choisissez un fichier
   (MP3, FLAC, WAV, OGG, M4A ou AAC). Le bouton ▶ permet de l'écouter.
   - Chaque photo reste affichée **au moins 4 secondes**. Si la musique est trop courte,
     l'application écrit « Musique trop courte pour… » et indique combien de photos retirer, ou
     quelle durée de musique choisir : elle ne retire jamais de photo toute seule.
   - Vérifiez le **titre du morceau** et l'**artiste** (corrigez-les, ou saisissez-les s'ils sont
     vides), puis cochez **Ces informations sont correctes**. C'est ce qui permet d'afficher le
     crédit musical sur la page de fin.
   - Le **volume** de la musique est ajusté automatiquement au niveau du club : rien à régler.
     Un avertissement peut apparaître (musique saturée, très dynamique…) ; il ne bloque jamais.
     Voir [Le son](le-son.md).

![Carte « Musique » : le morceau choisi, le titre, l'artiste et la case « Ces informations sont correctes » cochée](captures/app-carte-musique.png)

5. **Carte 4, Page titre et page de fin** : cette carte règle l'apparence de la vidéo.
   - **Fond** : **Blanc (texte noir)** ou **Noir (texte blanc)**. Le choix vaut pour toute la
     vidéo (pages, photos, fondus).
   - **Titres et auteur de Lightroom** reprend ce que vous avez écrit dans Lightroom. Choisissez
     **Saisir moi-même** pour tout écrire dans l'application.
   - **Page titre** : saisissez le **titre du diaporama** et l'**auteur** (obligatoires), et au
     besoin un **sous-titre** (par exemple « Automne 2026 »). L'auteur n'apparaît que sur la
     page titre. Si vos photos ont plusieurs auteurs, choisissez-en un, ou cliquez sur **Confirmer**.
     Pour ne plus le saisir, inscrivez un **auteur par défaut** dans les
     [**Paramètres**](parametres.md) (l'engrenage en haut à droite) : il est proposé pour chaque
     nouveau diaporama, à la place de l'auteur trouvé dans les photos.
   - **Titre des photos** : **Afficher** ou **Ne pas afficher** le titre sur chaque photo, et
     dans quel coin. Le titre s'écrit en petit, sans fond, dans la marge autour de la photo
     (au-dessus ou au-dessous selon le coin) : il ne touche jamais la photo. Un titre trop long
     est raccourci par « … ».
   - **Page de fin** : la case **Ajouter une page de fin** est cochée au départ. Écrivez un
     texte (3 lignes au plus) ou cliquez sur une suggestion (« Merci de votre attention »,
     « Fin », « Club photo AL »). Si la musique est renseignée et confirmée, une ligne
     **« Musique : titre — artiste »** s'ajoute sous un petit trait. Pour ne pas avoir de page
     de fin, décochez la case : la vidéo se termine alors sur un écran uni de 2 secondes.
   - Dans la colonne de droite, les onglets **Page titre**, **Photo** et **Page de fin** montrent
     le résultat avant de créer la vidéo.

![Carte « Page titre et page de fin » : choix du fond, titre, auteur et sous-titre](captures/app-carte-page-titre.png)

![Suite de la carte : case « Ajouter une page de fin », texte, suggestions et crédit musical](captures/app-carte-page-de-fin.png)

![Aperçu de la page de fin sur fond blanc : le texte, un trait, puis « Musique : Clair de lune — Claude Debussy »](captures/app-apercu-page-de-fin.png)

![Le même aperçu avec le fond « Noir (texte blanc) »](captures/app-apercu-fond-noir.png)

![Aperçu d'une photo sur fond noir, avec son titre en haut à gauche](captures/app-apercu-photo-fond-noir.png)

6. **Carte 5, Vidéo** : cliquez sur **Aperçu 540p** pour voir rapidement le résultat, en qualité réduite (facultatif),
   puis sur **Créer la vidéo…**. La colonne de droite (« Votre diaporama ») indique ce qu'il
   reste à faire et la durée de la vidéo.
7. Choisissez **le dossier et le nom** de la vidéo. Enregistrez-la **ailleurs que dans le dossier
   des photos** (celui-ci n'est jamais modifié). Évitez un dossier synchronisé par OneDrive ou
   iCloud pendant la création.
8. Une barre de progression s'affiche. **Laissez l'ordinateur allumé et l'application ouverte**
   jusqu'au message **« Votre vidéo est prête »**. Vous pouvez annuler à tout moment : aucun
   fichier incomplet n'est laissé.
9. Une ligne **Son** indique « Son : niveau du club ✓ » ou « Son : à vérifier » avec la
   raison (voir [Le son](le-son.md)) ; la vidéo est livrée dans les deux cas.
10. Cliquez sur **Lire** pour la regarder, ou sur **Afficher dans le Finder** (Mac) /
   **Afficher dans l'Explorateur** (Windows) pour la retrouver.

![Carte « Vidéo » : « Votre vidéo est prête », la ligne « Son : niveau du club », puis les boutons « Lire » et « Afficher dans le Finder »](captures/app-carte-video-prete.png)

La vidéo est un fichier **MP4 en 1080p**, un format que lisent la plupart des ordinateurs.
Sa durée est celle de la musique, plus **10 secondes** d'ouverture (page titre) et **9 secondes**
de page de fin (**2 secondes** si vous n'en avez pas).

## Titres suggérés

Pour les photos qui n'ont pas de titre, le bouton **Suggérer les titres manquants** (carte
Photos) propose un titre d'après ce que vous avez déjà écrit dans Lightroom : la **légende**, les
**mots-clés** et le **lieu**. L'application ne regarde pas l'image, n'utilise pas Internet et ne
se sert jamais de la date seule.

- Chaque titre proposé porte l'étiquette **Titre suggéré** et un bouton **Valider**. Il s'affiche
  dans la vidéo comme n'importe quel titre : vérifiez-le, ou corrigez-le directement (l'étiquette
  disparaît dès que vous le modifiez).
- Le filtre **Titres suggérés** les rassemble, avec **Valider tous les titres suggérés**.
- Les photos qui ont déjà un titre ne sont jamais touchées, et rien n'est écrit dans vos
  fichiers ni dans Lightroom.
- Si vous **effacez** un titre, la photo redevient « sans titre » : un nouveau clic sur le bouton lui
  propose de nouveau un titre.
- Si une photo n'a rien de tout cela, l'application essaie son **nom de fichier**, à condition
  qu'il veuille dire quelque chose (« Pont-de-Québec.jpg » donne « Pont de Québec » ; « 0001.jpg »
  ou « IMG_1234.jpg » ne donnent rien). Avec le paramètre du club, les fichiers sont numérotés :
  cela ne sert donc qu'aux photos exportées autrement.
- Si une photo n'a ni légende, ni mot-clé, ni lieu, ni nom parlant, elle reste sans titre : saisissez-le
  vous-même, ou ajoutez ces informations dans Lightroom puis refaites l'export.

![Carte « Photos », filtre « Titres suggérés » : trois photos avec un titre proposé, l'étiquette « Titre suggéré » et le bouton « Valider »](captures/app-titres-suggeres.png)

## Retirer un projet de la liste de l'accueil

Sur l'accueil, chaque projet récent a un bouton **Retirer**. L'application demande confirmation,
puis oublie ce projet : les titres, l'ordre et les réglages faits dans l'application sont perdus.
**Votre dossier de photos n'est pas touché.** En rouvrant le dossier plus tard, vous repartez à
zéro.

## Si quelque chose ne va pas

| Message ou problème | Que faire |
|---|---|
| « Ce dossier ne contient aucune photo JPEG » | Vérifiez que vous avez choisi le dossier exporté, pas son dossier parent. |
| « … ne suit pas la numérotation de Lightroom » | Le dossier contient des fichiers qui ne viennent pas de l'export. L'application les place à la fin : cliquez sur **Les ignorer**, ou refaites l'export dans un dossier vide. |
| « 5 sans titre » (carte Photos) | Facultatif. Cliquez sur **Sans titre** pour les voir, et saisissez les titres dans l'application, essayez **Suggérer les titres manquants**, ou ajoutez-les dans Lightroom puis réexportez. |
| « 3 titres suggérés à vérifier » | Facultatif. Cliquez sur **Titres suggérés** pour les relire, puis sur **Valider** (ou corrigez-les). Ils figurent dans la vidéo tels quels. |
| « Musique trop courte… » | Choisissez une musique plus longue, ou retirez le nombre de photos indiqué. |
| « ffmpeg est introuvable » | Réinstallez CPAL Diaporama. |
| La vidéo a échoué | Vérifiez l'espace libre sur le disque et réessayez dans un autre dossier. |

Pour toute autre difficulté, écrivez au club et joignez, si possible, le journal de l'application (un
fichier texte qui note ce qu'elle a fait) :

1. Cliquez sur le bouton **i** (**À propos**) en haut à droite de la fenêtre.
2. Cliquez sur **Ouvrir les journaux**. Un dossier s'ouvre.
3. Joignez le fichier le plus récent à votre message.

Le journal peut contenir des noms de dossiers et de fichiers : ne le publiez pas sur Internet sans
l'avoir relu.
