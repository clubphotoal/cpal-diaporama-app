# Le son : volume ajusté au niveau du club

Toutes les vidéos du club sont projetées dans la même salle. CPAL Diaporama ajuste donc
automatiquement le **volume** de la musique pour que chaque vidéo sonne aussi fort que les
autres, quelle que soit la source : un morceau très fort est baissé, un enregistrement faible
est remonté. Il n'y a **rien à régler**.

Le volume est seulement monté ou baissé d'un bloc : la musique n'est ni compressée ni déformée.
Votre fichier de musique d'origine n'est jamais modifié.

## Sur la carte Musique

La carte **Musique** affiche la ligne neutre **« Volume ajusté automatiquement au niveau du
club. »** Quelques secondes après le choix du morceau, elle peut aussi afficher un
**avertissement** (la vidéo se crée quand même). La liste « Votre diaporama » indique alors
« son à vérifier » à côté de la musique, sans jamais bloquer le bouton **Créer la vidéo…**.

| Message | Ce que vous pouvez faire |
|---|---|
| « La musique d'origine est saturée par endroits (son qui grésille). Choisissez une autre version du morceau si vous en avez une. » | Prendre une autre version du fichier (meilleure qualité). |
| « Morceau très dynamique : la vidéo sera un peu moins forte que les autres (environ X dB). » | Rien : pour ne pas abîmer le son, l'application ne remonte pas davantage ce morceau. |
| « Enregistrement très faible : le volume a été fortement remonté. » | Écouter l'aperçu : un souffle peut devenir audible. |
| « La musique contient un long silence (environ X s). » | Vérifier que ce silence est voulu. |

## À la fin de la création : la ligne « Son »

Sur la carte **Vidéo**, une fois « Votre vidéo est prête », une ligne **« Son »** donne le
résultat de la mesure faite sur la vidéo produite :

- **« Son : niveau du club ✓ »** : la vidéo est au même volume que les autres vidéos du club.
- **« Son : à vérifier »**, suivi d'une ou plusieurs phrases marquées ▲ : par exemple une musique
  saturée, un morceau très dynamique (vidéo un peu moins forte), ou un niveau qui n'a pas pu être
  mesuré (la musique est alors utilisée telle quelle). **La vidéo est toujours livrée** : ces
  messages ne bloquent jamais la création.
- **« Détails techniques »** (cliquez pour l'ouvrir) donne les mesures, utiles seulement si vous
  demandez de l'aide, par exemple
  « Niveau mesuré : −18,1 LUFS · crête : −2,0 dBTP · correction : −6,8 dB ».

Le niveau est aussi inscrit dans le fichier vidéo lui-même, ce qui permet de le contrôler plus tard.

## Vérifier le son de vidéos déjà produites

Par exemple avant une projection :

1. Cliquez sur l'engrenage ([**Paramètres**](parametres.md)) en haut à droite de la fenêtre.
2. Dans la section **Niveau sonore**, cliquez sur **Vérifier le son de vidéos…** : une fenêtre
   de sélection s'ouvre.
3. Choisissez une ou plusieurs vidéos (MP4, MOV, M4V, MKV ou AVI), puis validez.
4. Une phrase s'affiche pour chaque vidéo : « Conforme au niveau du club. », ou les problèmes
   trouvés (marqués ▲). Une vidéo produite avant l'ajout de cette fonction est mesurée
   directement (« Produite avant le contrôle du son… »).

![Fenêtre « Paramètres » après la vérification de trois vidéos : deux sont conformes, une est signalée par ▲ comme un peu moins forte](captures/app-verifier-son.png)

Le bouton **Annuler** arrête la vérification. Rien n'est enregistré ni modifié : les vidéos sont
seulement lues, et les résultats disparaissent quand vous fermez la fenêtre.
