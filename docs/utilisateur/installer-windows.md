# Installer CPAL Diaporama sur Windows

Il faut **Windows 10 ou Windows 11** (64 bits).
**Aucun droit d'administrateur n'est nécessaire** : l'application s'installe dans votre dossier
personnel.

Temps nécessaire : environ 5 minutes. Vous ne le faites qu'une seule fois.

## 1. Télécharger l'installateur

1. Ouvrez la [page de téléchargement de CPAL Diaporama](https://github.com/clubphotoal/cpal-diaporama-app/releases). Repérez la version la
   plus récente (la première en haut de la page).
2. Sous cette version, ouvrez la section **Assets** : c'est la liste des fichiers à télécharger.
3. Téléchargez le fichier qui se termine par **`-Windows-x64-setup.exe`**.
4. Il se range dans votre dossier **Téléchargements**.

L'image montre une version plus ancienne : le numéro et la présentation de la page peuvent différer.

![Page d'une version sur GitHub ; dans la section Assets, le fichier « CPAL-Diaporama-0.9.0-beta.4-Windows-x64-setup.exe » est entouré en rouge](captures/win-github-versions.png)

Votre navigateur peut demander si vous voulez **conserver** ce fichier. Choisissez **Conserver**.

## 2. Lancer l'installateur : l'avertissement possible de Windows

L'installateur **n'est pas « signé »** : le club ne paie pas le certificat qui permettrait à Windows
de reconnaître son auteur. Windows peut donc afficher, au premier lancement, un écran bleu :
**« Windows a protégé votre ordinateur »**. Il n'apparaît pas sur tous les ordinateurs : si
l'installateur s'ouvre directement, passez à la section 3. Cet écran ne veut pas dire qu'un virus a
été trouvé : Windows signale qu'il ne connaît pas ce fichier. Continuez seulement si vous l'avez
téléchargé depuis la page indiquée à la section 1.

1. Double-cliquez sur le fichier téléchargé.
2. Si l'écran bleu apparaît, cliquez sur **Informations complémentaires** (le texte en petit, sous le
   message). **Ne cliquez pas sur « Ne pas exécuter ».**
3. Un bouton **Exécuter quand même** apparaît en bas. Cliquez dessus.

Une fois les informations affichées, la ligne « Application » indique le nom du fichier téléchargé
(`CPAL-Diaporama-…-setup.exe`).

## 3. Suivre l'installation

1. L'installateur s'affiche en français. Cliquez sur **Suivant** à chaque page, puis sur
   **Installer**. Aucune demande de mot de passe administrateur ne doit apparaître.
2. L'application a besoin de WebView2, un composant d'affichage de Microsoft. Il est déjà présent
   sur la plupart des ordinateurs. S'il manque, l'installateur le télécharge tout seul : il faut
   alors une connexion Internet.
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
- **Un antivirus bloque le fichier** : ne désactivez pas votre antivirus. Écrivez au club, qui pourra
  vérifier que le fichier est bien celui qu'il a publié.
- **Toujours bloqué ?** Écrivez au club, ou ouvrez un [signalement public](https://github.com/clubphotoal/cpal-diaporama-app/issues)
  (compte GitHub requis). Indiquez votre version de Windows.

Suite : [Installer le paramètre d'export dans Lightroom](parametre-lightroom.md).
