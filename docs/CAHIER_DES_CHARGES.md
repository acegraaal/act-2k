# Cahier des charges — AC Car Tuner

## 1. Objet

Application companion d'Assetto Corsa. Elle permet à un joueur d'Assetto Corsa de modifier la physique de ses voitures (officielles ou mods) sans éditer de fichiers à la main, de revenir à l'origine à tout moment, et de partager ses réglages avec d'autres joueurs, y compris pour rouler ensemble sur un serveur privé.

## 2. Utilisateurs

- Joueur sur PC Windows 10 ou 11, avec ou sans Content Manager, souvent avec beaucoup de mods.
- Pas forcément technique : l'outil doit expliquer chaque réglage simplement et ne jamais casser une voiture.
- Petits groupes d'amis qui roulent sur un serveur dédié commun.

## 3. Contraintes

| Contrainte | Exigence |
|---|---|
| Plateforme | Windows 10/11 x64, un seul fichier `.exe`, sans Python ni autre runtime à installer |
| Fichiers du jeu | le `data.acd` d'origine n'est jamais supprimé ni écrasé sans copie |
| Compatibilité serveur | le `data.acd` écrit doit être identique octet pour octet chez tous les joueurs qui ont les mêmes réglages |
| Sécurité | interface servie uniquement sur `127.0.0.1`, jeton aléatoire par lancement, contrôle de l'en-tête `Host` ; tout preset importé est validé |
| Données | `%APPDATA%\ACCarTuner` (configuration, presets, sauvegardes), compatible avec la version 1.x |
| Hors ligne | tout fonctionne sans Internet ; seule la vérification des mises à jour en a besoin |

## 4. Fonctions

### 4.1 Voitures
- **F1** Détecter le dossier du jeu (registre Steam, bibliothèques Steam, lecteurs courants). Sinon, le demander, avec une aide pour le trouver.
- **F2** Lister les voitures avec nom, marque, logo et état : d'origine, modifiée, illisible, à réparer.
- **F3** Recherche, filtres (toutes, favorites, modifiées, illisibles), tri, favoris.
- **F4** Lire le `data.acd` en mémoire. Si la clé ne correspond pas au nom du dossier, essayer les noms des fichiers `.kn5`. Une voiture illisible est signalée et jamais modifiée.

### 4.2 Réglages
- **F5** Réglages principaux groupés (poids, moteur, turbo, suspensions, pneus, freins, transmission), avec une aide pour chacun.
- **F6** Courbe de couple et de puissance (turbo inclus), facteur global de puissance de 50 à 300 %.
- **F7** Édition de tous les fichiers `.ini` et `.lut`, avec la valeur d'origine en regard.
- **F8** Assistant : cartes de réglages relatifs à la voiture (rabaisser, moins de roulis, plus souple, plus stable, grip, puissance, poids, freins, drift). Jauge de −100 % à 300 %, toujours calculée depuis l'origine. Aperçu des changements avant validation.
- **F8b** Géométrie : carrossage et pincement par essieu. La plage de carrossage du menu Réglages du jeu (`setup.ini`) s'élargit automatiquement, gauche et droite ensemble.
- **F9** Avertissements, sans blocage, seulement pour les valeurs vraiment extrêmes.
- **F10** Les valeurs écrites gardent le format d'origine (nombre de décimales, commentaires, espaces, fins de ligne).

### 4.3 Appliquer / remettre d'origine
- **F11** Appliquer : copie de sécurité de l'original, écriture de `data/` avec un marqueur, mise de côté de `data.acd` (`data.acd.accartuner`), écriture d'un `data.acd` modifié au format du jeu.
- **F12** Remettre d'origine : suppression de ce que l'app a écrit, remise en place de l'original. Si l'original mis de côté a été abîmé, il est restauré depuis la copie de sécurité.
- **F13** Détecter les voitures abîmées par une ancienne version et expliquer comment les réparer.
- **F14** Tunes coupés ou actifs : toutes les voitures modifiées repassent d'origine (pour un serveur public), les réglages sont mémorisés, puis remis en un clic.

### 4.4 Presets et partage
- **F15** Sauvegarder les réglages en preset : adaptable (pourcentages, utilisable sur d'autres voitures) ou valeurs exactes.
- **F16** Un preset contient aussi les valeurs exactes, l'empreinte des fichiers d'origine et, si la voiture est appliquée avec ces réglages, le `data.acd` obtenu.
- **F17** Export en fichier `.actuner.json` ou en code texte `ACT1:` (compressé).
- **F18** Import par bouton, collage ou glisser-déposer. L'app ouvre la voiture concernée. Si c'est la même voiture et que le `data.acd` est inclus, il est installé tel quel : même checksum que l'auteur, quelle que soit la version du mod du destinataire.
- **F19** Après installation, comparaison avec l'empreinte de l'auteur : identique ou différent.

### 4.5 Serveur privé
- **F20** Code court (`XXXX-XXXX`, MD5 du `data.acd`) affiché sous chaque voiture.
- **F21** Dossier du serveur optionnel : copie automatique du `data.acd` à chaque application, avec sauvegarde de l'ancien fichier du serveur.
- **F22** Comparaison voiture par voiture avec le serveur, et préparation d'un dossier à copier sur un serveur distant.

### 4.6 Programme
- **F23** Premier lancement : installation dans `%LOCALAPPDATA%\Programs\AC Car Tuner`, raccourcis Bureau et menu Démarrer. Les fichiers de l'ancienne version Python sont retirés.
- **F24** Une seule instance : un second lancement met la fenêtre existante au premier plan.
- **F25** Mises à jour : vérification au démarrage (désactivable) et à la demande depuis le menu de version, en bas à gauche. Le patch note de toutes les versions manquées est affiché. Choix : *Mettre à jour et redémarrer*, *Plus tard*, *Ignorer cette version*.
- **F26** Autres versions : liste des versions publiées et retour à une version précédente.
- **F27** Téléchargement vérifié (signature `MZ`, empreinte SHA-256 publiée avec la release). En cas d'échec, l'ancienne version reste en place.
- **F28** Désinstallation depuis les paramètres, avec remise d'origine des voitures en option. Les presets et sauvegardes sont conservés.
- **F29** Thème clair, sombre ou automatique, couleur d'accent, taille de l'interface.

## 5. Exigences d'interface

- Fenêtre native (WebView2) avec l'icône de l'app. Repli sur Edge en mode application.
- Aucune écriture dans le jeu sans action explicite (« Appliquer », « Installer », « Remettre d'origine », « Couper les tunes »).
- Chaque action qui écrit montre d'abord la liste des changements, avec la valeur d'origine.
- Raccourcis clavier : `Ctrl+F` pour la recherche, `Ctrl+S` pour appliquer, `Échap` pour fermer, `↑` `↓` pour ajuster une valeur (`Maj` pour aller plus vite).
- Animations courtes (moins de 400 ms), désactivées si Windows demande de réduire les animations.

## 6. Format `data.acd`

En-tête optionnel de 8 octets (entier négatif au début). Puis, pour chaque fichier : longueur du nom (int32), nom (latin-1), longueur du contenu (int32), puis chaque octet `b` codé sur 4 octets : `(b + clé[i mod n]) & 0xFF`, suivi de trois zéros. La clé est dérivée du nom du dossier de la voiture, en minuscules. Relire puis réécrire un original redonne exactement les mêmes octets.

## 7. Validation

- Tests unitaires (`cargo test`) : clé et format `data.acd`, `.ini` et `.lut`, arrondis, versions.
- Test différentiel contre la version 1.x de référence (Python), sur 10 voitures réelles : réponses de l'API et fichiers écrits comparés, `data.acd` identiques octet pour octet, plus de 1 000 comparaisons sans écart.
- Tests de l'interface dans Chrome : tous les écrans, thèmes clair et sombre, aucune erreur JavaScript.
- Avant chaque release : compilation Windows dans GitHub Actions, tests, publication avec empreinte SHA-256.
