# Captures à fournir

Captures que seule une vraie machine permet de faire. Déposez le fichier PNG dans ce dossier
sous le nom indiqué, puis remplacez le marqueur `<!-- capture à fournir : … -->` de la fiche par
`![texte alternatif](captures/nom.png)`.

Conseils : pas de données personnelles (nom d'utilisateur, courriel, photos de personnes : les
flouter), recadrage serré sur l'élément utile.

## Reste à faire

| Fichier | Fiche | Ce qu'il faut montrer |
|---|---|---|
| `mac-github-versions.png` | installer-mac (§ 1) | À refaire : l'image actuelle montre un brouillon de la 0.9.0-beta.4. Page publique de la version courante, section **Assets** ouverte, fichier `-macOS.dmg` entouré en rouge |
| `win-github-versions.png` | installer-windows (§ 1) | À refaire, même raison : fichier `-Windows-x64-setup.exe` entouré en rouge |
| `win-smartscreen.png` | installer-windows (§ 2) | À refaire avec l'installateur de CPAL Diaporama (l'ancienne image, retirée, montrait un autre programme) : l'écran bleu avant et après le clic sur « Informations complémentaires » |

Quand les deux images `*-github-versions` sont remplacées, retirez des fiches la phrase « L'image
montre une version plus ancienne ».

## Facultatif

| Fichier | Fiche | Ce qu'il faut montrer |
|---|---|---|
| `mac-autorisation-dossier.png` | installer-mac (§ 4) | Demande « CPAL Diaporama voudrait accéder aux fichiers du dossier… », si elle apparaît un jour au choix d'un dossier dans Documents, Images ou Bureau |

## Déjà intégrées

Mac : `mac-dmg-glisser`, `mac-non-ouvert`,
`mac-reglages-ouvrir-quand-meme`, `mac-ouvrir-quand-meme-confirmer`, `mac-mot-de-passe`.
Windows : `win-installateur-termine`. Lightroom : `lr-menu-parametre-predefini`,
`lr-fichier-parametre-enregistre`, `lr-importer-parametre`, `lr-collection-selectionnee`
(vignettes floutées), `lr-export-dossier-destination` (liste de fichiers floutée). Application : `app-enregistrer-parametre`
et les captures `app-*`, prises dans un navigateur avec les données fictives (`npm run dev`). Refaites pour la 1.2.0-beta.1
(sauf `app-enregistrer-parametre`) ; dans `app-a-propos` et `app-mise-a-jour`, les numéros de
version et les notes fictifs ont été remplacés par des exemples réalistes.

Les originaux non floutés ne sont pas dans le dépôt.
