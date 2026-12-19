# Les mises à jour

CPAL Diaporama peut vérifier lui-même si une nouvelle version existe. C'est **facultatif** : rien
n'est vérifié ni installé sans votre accord.

## La question du premier lancement

Au premier lancement, l'application demande : « Vérifier les mises à jour une fois par jour ? »
Trois choix, aucun présélectionné :

- **Non** : l'application ne vérifie jamais d'elle-même (le bouton manuel reste disponible) ;
- **Oui, versions stables** : seulement les versions terminées et testées ;
- **Oui, y compris les bêtas** : les versions d'essai, proposées avant les stables. Elles peuvent
  contenir des défauts.

![Fenêtre « Vérifier les mises à jour une fois par jour ? » avec trois boutons : « Non », « Oui, versions stables » et « Oui, y compris les bêtas »](captures/app-question-mises-a-jour.png)

Tant que vous n'avez pas répondu, aucune vérification automatique n'est faite. Vous pouvez changer
d'avis à tout moment dans la fenêtre « À propos ».

## Vérifier à la demande, ou changer d'avis

Cliquez sur le bouton **i** (**À propos**) en haut à droite de la fenêtre :

- **Vérifier les mises à jour** cherche tout de suite une nouvelle version, sans ouvrir votre
  navigateur ;
- **Désactivées**, **Stables** ou **Bêtas** change votre choix pour les vérifications automatiques.

![Fenêtre « À propos de CPAL Diaporama » : la version, le bouton « Vérifier les mises à jour » et le choix « Désactivées », « Stables » ou « Bêtas »](captures/app-a-propos.png)

Le bouton fonctionne même si vous avez répondu **Non** : l'application fait alors une seule
vérification, parmi les bêtas si votre version est une bêta, parmi les stables sinon. Attendez
60 secondes entre deux vérifications.

| Message | Ce qu'il veut dire |
|---|---|
| « Aucune mise à jour : vous avez la version la plus récente… » | Rien à faire. |
| « Aucune version n'a été trouvée sur GitHub pour le moment. » | Aucune version n'est encore publiée pour votre choix (par exemple, pas encore de version stable). |
| « Impossible de vérifier les mises à jour pour le moment. » | Vérifiez votre connexion Internet, puis réessayez plus tard. |
| « Une vérification vient d'avoir lieu. » | Patientez une minute. |

## Ce qui est envoyé

Au plus **une fois par jour**, ou quand vous cliquez sur **Vérifier les mises à jour**, l'application
télécharge un petit fichier public depuis github.com (une seule requête HTTPS). Elle n'envoie ni nom,
ni compte, ni identifiant, ni information sur vos photos ou vos vidéos. GitHub voit cependant votre
adresse IP et l'en-tête standard du client, comme pour toute visite d'un site.

Si la requête échoue (pas de réseau, par exemple), l'application n'insiste pas : elle réessaie
seulement au créneau suivant, le lendemain.

## Quand une version est disponible

Une fenêtre s'ouvre avec le numéro de version, un badge « Bêta » s'il s'agit d'une version
d'essai, et les notes de la version (en texte simple). Trois choix :

- **Installer maintenant** : l'application télécharge la version, vérifie sa signature, l'installe
  puis **redémarre**. L'installation est refusée pendant la création d'une vidéo : attendez la fin ;
- **Plus tard** : la question revient à la prochaine vérification ;
- **Ignorer cette version** : elle n'est plus proposée automatiquement (le bouton manuel peut
  encore la montrer).

![Fenêtre « Mise à jour disponible » : le numéro de la version, l'étiquette « Bêta », les nouveautés et les boutons « Ignorer cette version », « Plus tard » et « Installer maintenant »](captures/app-mise-a-jour.png)

Sous Windows, l'installation se fait sans questions. Sous Mac, l'application n'est pas signée par
Apple : macOS peut redemander certaines autorisations après une mise à jour.

## Bêta et retour à la version stable

Vous pouvez passer de « stables » à « y compris les bêtas » et inversement dans « À propos ».
L'application ne **revient jamais en arrière** : elle ne propose que des versions plus récentes que
celle installée. Une bêta 1.3.0-beta.1 est plus ancienne que la 1.3.0. Si vous quittez les bêtas,
vous restez sur votre version jusqu'à la sortie d'une stable plus récente. Pour revenir plus tôt à
une version stable, réinstallez-la à la main depuis la page des versions.

## Linux

Aucun installateur n'est distribué pour Linux : aucune vérification automatique n'y est faite. Le
bouton **Vérifier les mises à jour** indique si une version plus récente existe, sans l'installer.

## Première version avec mises à jour

La version qui contient cette fonction doit être installée **à la main une dernière fois**
([Mac](installer-mac.md), [Windows](installer-windows.md)). Les suivantes pourront se mettre à
jour d'elles-mêmes.
