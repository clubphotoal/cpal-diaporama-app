# Prototype CPAL Diaporama

Maquette de l'interface, **sans fonctionnement réel** : aucun fichier n'est lu, rien n'est créé. Tout est simulé. Elle a servi à valider l'apparence et les messages avant le développement ; l'application (`app/`) a pu évoluer depuis.

## Ouvrir

Double-cliquez sur `index.html` (aucune installation, aucune connexion Internet). Fenêtre conseillée : au moins 1100 × 720.

Pour ouvrir directement un état : `index.html#termine`, `index.html#trop-courte`, etc. (mêmes noms que les boutons du panneau, voir ci-dessous).

## Panneau « Scénarios (prototype) »

En bas à gauche, entouré de pointillés violets : il **ne fait pas partie de l'application**. Cliquez dessus pour l'ouvrir, puis choisissez un état :

- **Accueil** : accueil, paramètre d'export absent / installé / à mettre à jour.
- **Dossier d'images** : aucun dossier, dossier chargé, dossier vide, fichiers ignorés, fichiers hors séquence.
- **Photos, page titre et page de fin** : plusieurs auteurs, aucun auteur, photos sans titre, page de fin avec crédit (`#fin-credit`), page de fin sans crédit avec une musique sans étiquettes (`#fin-sans-credit`), sans page de fin (`#sans-fin`), fond noir (`#fond-noir`, page titre, photos et page de fin avec crédit).
- **Musique** : aucune musique, musique trop courte (180 photos, 7:00).
- **Vidéo** : rendu en cours, annulé, terminé.
- **Système** : Mac / Windows (Finder ou Explorateur, Cmd ou Ctrl, dossier Films ou Vidéos, chemins).
- **Autres** : bandeau macOS (Mac seulement), taille de texte agrandie.

Le filtre « Toutes / Sans titre » de la carte Photos (compteurs en direct) affiche seulement les photos sans titre, avec leur vrai numéro, sans réordonnancement ; un titre saisi ne retire la photo qu'après « Actualiser la liste ». Le résumé « N sans titre » et la liste « Votre diaporama » y mènent directement. « Suggérer les titres manquants » propose des titres d'après les légendes, mots-clés et lieux de Lightroom (ou, en dernier recours, un nom de fichier parlant) : badge « Titre suggéré », bouton « Valider », filtre « Titres suggérés » avec « Valider tous les titres suggérés » et avertissement dans la liste « Votre diaporama ». Sur l'accueil, « Retirer » oublie un projet récent après confirmation (le dossier de photos n'est pas touché).

La carte 4 « Page titre et page de fin » propose, en plus de la page titre, une page de fin facultative (jamais bloquante) : un texte au choix (3 lignes, 120 caractères, suggestions cliquables) et, seulement si la musique est renseignée et confirmée, son crédit (« Musique : titre — artiste »). Elle s'aperçoit dans l'onglet « Page de fin » de la colonne de droite. Le réglage « Fond » (blanc par défaut, ou noir avec écriture blanche) en tête de cette carte s'applique à toute la vidéo : aperçus, lecteur simulé, titre des photos en texte blanc nu, liseré clair à la place de l'ombre et textes « blanc » devenant « noir ». Clôture : blanc 2 s, page de fin 5 s, blanc 2 s (ou blanc 2 s sans page de fin) ; durée totale = ouverture 10 s + musique + clôture.

Les actions de l'interface fonctionnent aussi pour de faux : « Choisir le dossier d'images… » (fenêtre simulée avec 3 dossiers), glisser un dossier (ou cliquer sur la zone), glisser-déposer des photos, « Créer la vidéo… » (fenêtre d'enregistrement simulée, progression, annulation).

## Contenu

`index.html` (page), `styles.css` (thème repris de CPAL Vidéo, une autre application du club), `app.js` (données fictives et comportements). La police Poppins n'est pas incluse : le prototype utilise la police du système.
