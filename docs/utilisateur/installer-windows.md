# Installer CPAL Diaporama sur Windows

Ce guide s'adresse aux membres du club. Il faut **Windows 10 ou Windows 11** (64 bits).
**Aucun droit d'administrateur n'est nécessaire** : l'application s'installe dans votre dossier
personnel.

Temps nécessaire : environ 5 minutes. Vous ne le faites qu'une seule fois.

## 1. Télécharger l'installateur

1. Ouvrez la [page de téléchargement de CPAL Diaporama](https://github.com/clubphotoal/cpal-diaporama-app/releases). Repérez la version la
   plus récente (la première en haut de la page), puis ouvrez sa section **Assets**.
2. Téléchargez le fichier qui se termine par **`-Windows-x64-setup.exe`**.
3. Il se range dans votre dossier **Téléchargements**.

![Page des versions sur GitHub : le fichier « CPAL-Diaporama-…-Windows-x64-setup.exe » est entouré en rouge](captures/win-github-versions.png)

Selon votre navigateur, il peut demander de confirmer que vous voulez **conserver** ce fichier
(un `.exe` peu courant). Choisissez **Conserver**.

## 2. Lancer l'installateur : l'avertissement SmartScreen

L'installateur du club **n'est pas « signé »** par un certificat commercial : le club n'a pas de
budget pour cela. Windows affiche donc, au premier lancement, un écran bleu :
**« Windows a protégé votre ordinateur »**. Ce n'est pas un virus : Windows signale simplement
qu'il ne connaît pas encore ce fichier.

1. Double-cliquez sur le fichier téléchargé.
2. Sur l'écran bleu, cliquez sur **Informations complémentaires** (le texte en petit, sous le
   message). **Ne cliquez pas sur « Ne pas exécuter ».**
3. Un bouton **Exécuter quand même** apparaît en bas. Cliquez dessus.

![À gauche, l'écran bleu avec le lien « Informations complémentaires » ; à droite, le même écran après le clic, avec le bouton « Exécuter quand même »](captures/win-smartscreen.png)

Sur l'écran de droite, la ligne « Application » indique le nom du fichier téléchargé
(`CPAL-Diaporama-…-setup.exe`) ; l'image ci-dessus a été prise avec un autre programme.

Si vous ne voyez pas « Informations complémentaires », cliquez directement sur le texte
« Windows a protégé votre ordinateur » : le lien est juste en dessous.

## 3. Suivre l'installation

1. L'installateur s'affiche en français. Cliquez sur **Suivant** puis sur **Installer**.
   Aucune demande de mot de passe administrateur ne doit apparaître.
2. Si Windows manque de composants d'affichage (WebView2), l'installateur les télécharge
   tout seul. C'est déjà présent sur presque tous les ordinateurs récents.
3. Sur la dernière page, laissez cochées **Lancer CPAL Diaporama** et (si vous le souhaitez)
   **Créer un raccourci sur le bureau**, puis cliquez sur **Fermer**. L'application s'ouvre
   (ou cherchez **CPAL Diaporama** dans le menu Démarrer).

![Dernière page de l'installateur : « Fin de l'installation de CPAL Diaporama », deux cases cochées et le bouton « Fermer »](captures/win-installateur-termine.png)

Pour désinstaller : **Paramètres › Applications › Applications installées › CPAL Diaporama**.
Vos réglages et vos projets restent conservés, même si vous installez plus tard une nouvelle
version par-dessus.

## En cas de problème

- **L'installateur ne se lance pas du tout** : faites un clic droit sur le fichier,
  **Propriétés**, cochez **Débloquer** en bas de l'onglet « Général », puis **OK**.
- **Un antivirus bloque le fichier** : demandez au club de vérifier l'empreinte du fichier
  (fichier `SHA256SUMS` de la page des versions).
- Toujours bloqué ? Écrivez au club en indiquant votre version de Windows.

Suite : [Installer le paramètre d'export dans Lightroom](parametre-lightroom.md).
