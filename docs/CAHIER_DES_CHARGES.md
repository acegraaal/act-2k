# Cahier des charges : AC Car Tuner

Version du document : 2.11.7. L'app est en bêta.

## 1. Objet

Application pour Assetto Corsa (Windows). Elle permet de régler la physique de ses voitures, officielles ou mods, sans ouvrir un seul fichier à la main, de revenir à l'origine à tout moment et de partager voitures et réglages avec ses amis.

## 2. Utilisateurs

- Joueur sur PC Windows 10 ou 11, avec ou sans Content Manager, souvent avec beaucoup de mods.
- Pas forcément technique : chaque réglage est expliqué avec des mots simples, et rien ne doit pouvoir casser une voiture.
- Petits groupes d'amis qui roulent ensemble sur un serveur privé.

## 3. Principes

1. **Le jeu n'est jamais abîmé.** Le fichier d'origine d'une voiture est toujours gardé. Rien n'est écrit dans le jeu sans un clic sur « Appliquer », « Enregistrer », « Installer » ou « Remettre d'origine ». Seule exception : l'app met à jour ses propres lignes de fumée, écrites par une ancienne version.
2. **Tout se comprend.** Peu de texte à l'écran, et un « ? » à côté de chaque réglage.
3. **Tout marche sans Internet.** Seules les mises à jour et la partie Social en ont besoin.
4. **Rien de caché.** Les changements sont listés avec la valeur d'origine en face.

## 4. Contraintes techniques

| Sujet | Exigence |
|---|---|
| Plateforme | Windows 10/11 x64, un seul `.exe`, aucun programme à installer à côté |
| Langage | Rust pour le programme, une page HTML intégrée pour l'interface (WebView2) |
| Fichiers du jeu | le `data.acd` d'origine n'est jamais supprimé ni écrasé sans copie |
| Serveurs privés | mêmes réglages sur la même version d'une voiture = `data.acd` identique octet pour octet |
| Données | `%APPDATA%\ACCarTuner` : préférences, presets, copies de sécurité |
| Carte graphique | la 3D est facultative : si elle est trop lente, l'app affiche la photo de la voiture |
| Fenêtre | utilisable à partir de 900 × 600, en thème clair, sombre ou automatique |

## 5. Fonctions

### 5.1 Voitures

- Trouver le dossier du jeu (Steam, puis emplacements courants), sinon le demander.
- Lister les voitures avec leur image et leur état. Une voiture réglée porte l'étiquette « modifié ». Une voiture illisible est signalée et jamais touchée.
- Rechercher, trier, filtrer (toutes, favorites, modifiées, illisibles).
- Montrer en haut de chaque voiture : masse, puissance, transmission, 0 à 100 estimé et moteur, avec la valeur d'origine quand elle a changé.

### 5.2 Voiture 3D

- Afficher le vrai modèle de la voiture, avec ses livrées.
- Créer ses propres livrées sans toucher à celles du mod : couleurs, finition et décors.
- Dans Réglages, le modèle suit la hauteur, le carrossage et les pneus choisis.
- Si le modèle est protégé par son auteur, l'onglet n'est pas proposé. La protection n'est jamais contournée.
- Vrai modèle ou photo, jamais de voiture dessinée.

### 5.3 Assistant

- Objectifs tout faits, rangés par thème : styles (circuit, montagne, drift, départ arrêté, facile, endurance, stance), moteur, transmission, suspensions, pneus et freins, poids et aéro.
- Un objectif dont la voiture n'a pas la pièce est grisé.
- Une jauge d'intensité, avec la valeur conseillée pour la voiture. Un objectif ne sort jamais des limites de sécurité.
- Sur une 4 roues motrices, les objectifs agissent sur le différentiel arrière, celui que le jeu utilise.

### 5.4 Réglages

La voiture et la liste de ses parties sont à gauche, les réglages de la partie choisie à droite. Chaque partie affiche le nombre de réglages modifiés. L'image ou la 3D se réduit ou se masque, et ce choix est gardé.

| Partie | Réglages |
|---|---|
| Moteur | puissance et courbe, turbo (ajout, retrait, pression, temps de réponse), limiteur, ralenti, inertie, frein moteur, seuils de casse |
| Transmission | roues motrices, rapports, différentiel ou réglages 4 roues motrices, temps de passage, embrayage, coup de gaz automatique, protection du moteur, antipatinage |
| Suspensions | hauteur, ressorts, débattement, butées, amortisseurs, barres antiroulis, menu de réglages du jeu |
| Roues et pneus | gomme, pression à froid, pression idéale, grip, dimensions, chauffe, carrossage, pincement, voie |
| Freins | force, répartition, frein à main, répartition réglable en roulant, ABS, température, disques rougis |
| Aéro | angle, appui et traînée de chaque élément |
| Direction | angle du volant, démultiplication, retour de force |
| Poids | masse, équilibre avant / arrière, essence |

Règles :

- Un réglage n'apparaît que si la voiture l'a dans ses fichiers et s'il a un effet dans le jeu.
- Un réglage oui / non est un interrupteur.
- L'avant et l'arrière d'un même réglage sont ensemble.
- Les longueurs s'affichent en millimètres, les répartitions et les blocages en %. Le fichier du jeu garde son écriture.
- Chaque réglage chiffré a un curseur, quand sa valeur d'origine permet de calculer des limites : zone conseillée, zone un peu loin, zone trop loin, avec ce que ça provoque.
- Chaque « ? » dit ce qui change si on monte, si on baisse, et donne un conseil.
- L'app prévient, sans bloquer, quand l'embrayage va patiner, quand le moteur va casser ou quand les ressorts et les amortisseurs ne vont plus ensemble.
- Un bouton « Origine » par réglage et par carte.

### 5.5 Accélérations

- S'ouvrent en cliquant sur « 0 à 100 » en haut d'une voiture. Pas d'onglet, pas d'animation : le résultat tout de suite, en 2D.
- 0 à 100, 0 à 200, 400 m, 1 000 m et vitesse max, contre l'origine ou une autre voiture.
- Calcul avec la masse, le couple, le turbo, les rapports, le grip et l'air. C'est une estimation, pas une mesure prise dans le jeu.

### 5.6 Presets

- Chaque voiture réglée a un preset automatique, créé et mis à jour quand on applique. Il reste après une remise d'origine.
- Enregistrer, renommer, mettre à jour, supprimer et charger des réglages, sans limite de nombre.
- Mettre à jour garde la version d'avant : un clic pour y revenir, avant d'appliquer.
- L'onglet Presets d'une voiture ne montre que les siens. Ceux des autres voitures sont derrière un bouton.
- Une page rassemble tous les presets, par voiture, avec recherche et actions par lot.
- Reconnaître la voiture d'un preset même si son dossier ou son nom diffère un peu, d'après ses fichiers d'origine ou les mots de son nom.
- Un preset déjà présent n'est jamais recopié.
- Preset adaptable (utilisable sur une autre voiture) ou valeurs exactes.
- Partager par fichier, par code ou à un ami.

### 5.7 Fichiers

- Voir et modifier tous les fichiers `.ini` et `.lut` de la voiture, avec la valeur d'origine en face.
- Garder le format d'origine : décimales, commentaires, espaces, fins de ligne.

### 5.8 Expérimental

- Son de la voiture, y compris sur les voitures protégées :
  - depuis un zip, 7z, rar, un dossier ou un `.bank` avec son `GUIDs.txt` ; les noms sont adaptés à la voiture ;
  - depuis une autre voiture installée, ou depuis la liste des sons déjà ajoutés ;
  - une archive de son présente dans les téléchargements est proposée ;
  - son du dehors ou du cockpit partout ;
  - volume de chaque bruit (demande Custom Shaders Patch), enregistré dans un bloc à part de `ext_config.ini` ;
  - pétarades : elles changent `sounds.ini`, donc elles s'appliquent comme un réglage.
  - Le son d'origine est copié hors du jeu avant tout changement et revient en un clic. « Remettre d'origine » enlève aussi le son, les volumes et la fumée.
  - Envoyé avec la voiture ou le preset si on le veut : le son se met tout seul chez l'ami, qui peut revenir à celui du mod. D'une archive, l'app ne lit que les fichiers de son.
- Rupteur : doux, origine ou hard cut.
- Boost par rapport : moins de turbo sur les premiers rapports.
- Fumée à l'échappement (demande Custom Shaders Patch) : quantité, durée du nuage, couleur, et sortie si le mod ne la donne pas. Elle doit rester visible à toutes les vitesses, moteur chaud compris. Elle ne change pas le `data.acd`, donc rien pour les serveurs.

### 5.9 Appliquer et remettre d'origine

- Appliquer : copie de sécurité de l'original, puis écriture du fichier modifié.
- Remettre d'origine : ce que l'app a écrit est retiré et l'original est remis. S'il a été abîmé, il revient de la copie de sécurité.
- « Tunes actifs » : un interrupteur remet toutes les voitures d'origine pour un serveur public, puis les remet comme avant.

### 5.10 Serveur privé

- Un code court sous chaque voiture : même code = même fichier.
- Comparer ses voitures avec celles du serveur et copier les bons fichiers.
- Aider à trouver la voiture qui provoque une erreur de checksum.

### 5.11 Social (facultatif)

- Compte avec pseudo, code ami et code de récupération. Profil public ou privé.
- Amis, groupes, discussions, comparaison des voitures, propositions et demandes de voitures.
- Envoyer une voiture : elle part toujours dans sa version d'origine, avec ses presets si on le veut. 2 Go au maximum, avec reprise et annulation. Plusieurs amis et groupes à la fois ; une personne choisie en direct et dans un groupe la reçoit une fois et la voit dans les deux discussions.
- Serveurs : un drive de mods par groupe. Voitures et maps, avec nom, image, taille, auteur de l'ajout et date.
  - Accès donné par l'admin, joueur par joueur : aucun (par défaut), installer, ou installer et ajouter. Sans accès, rien n'est affiché.
  - Réservé aux membres du groupe. Un mod se retire par celui qui l'a ajouté ou par le créateur du groupe.
  - La voiture part dans sa version d'origine. Les voitures et maps du jeu et les mods protégés n'y vont pas.
  - Seuls les fichiers utiles à une voiture ou à une map sont installés, jamais un programme. L'archive est vérifiée avant.
  - Remplacer une autre version garde l'ancienne de côté.
  - Gestionnaire pour l'admin : choisir plusieurs mods, les supprimer, programmer leur suppression ou les protéger. En option, suppression des mods plus téléchargés et place faite quand c'est plein. La date de départ est affichée aux membres.
  - Le serveur garde toujours 12 Go de libre par défaut.
  - 2 Go par mod. Place totale et place par joueur réglables. Un même fichier dans plusieurs groupes n'est stocké qu'une fois.
- Chaque voiture envoyée ou reçue garde sa ligne dans la discussion, avec son état. Un échec se voit et se réessaie. Le serveur garde le fichier 3 jours.
- Tant que le serveur ne répond pas ou est en maintenance, tout le reste de l'app marche normalement.

### 5.12 Signaler un bug ou donner son avis

- Un bouton toujours visible. L'utilisateur choisit bug, avis ou idée, écrit son texte et ajoute des fichiers ou des captures (100 Mo et 20 fichiers au maximum, programmes refusés).
- L'app crée un seul `.zip` : texte, fichiers, versions, voiture ouverte, réglages modifiés, derniers messages d'erreur. Les journaux du jeu seulement si l'utilisateur coche la case.
- Connecté dans Social, l'utilisateur l'envoie directement à la personne qui gère l'app ; les autres joueurs n'y ont pas accès. 10 rapports par jour au maximum.
- Non connecté, ou si le serveur ne répond pas, le fichier reste sur le PC et l'utilisateur le transmet lui-même. Rien n'est perdu.
- Rien ne part sans un clic sur « Envoyer ». Le rapport ne contient jamais le compte Social, les amis, les discussions ni les fichiers de la voiture. Le chemin du dossier personnel est retiré des textes que l'app ajoute.
- Un mot au premier lancement rappelle que l'app est en bêta et où signaler un souci.

### 5.13 Programme

- Premier lancement : installation dans le dossier de l'utilisateur, raccourcis Bureau et menu Démarrer.
- Une seule fenêtre à la fois.
- Mise à jour au démarrage, sans rien demander. Si des changements ne sont pas appliqués, elle attend. En cas d'échec, l'ancienne version reste utilisable.
- Notes de version affichées après la mise à jour. Retour possible à une version précédente.
- Désinstallation, avec remise d'origine des voitures en option. Presets et copies de sécurité gardés.

## 6. Interface

- Couleurs sobres. Une couleur d'accent, modifiable, pour ce qui est choisi ou modifié.
- Un élément modifié se voit tout de suite : étiquette pleine avec le mot « modifié », jamais un simple point.
- Le texte reste lisible sur tous les fonds. Aucun décor (neige, lumières) derrière les réglages.
- En période de fêtes : un petit bonnet sur le logo, désactivable dans les paramètres.
- Animations courtes, coupées si Windows demande de les réduire.
- Clavier : `Ctrl+F` rechercher, `Ctrl+S` appliquer, `Échap` fermer, `↑` `↓` ajuster une valeur (`Maj` pour aller plus vite).

## 7. Sécurité

- L'interface n'est servie que sur `127.0.0.1`, avec un jeton aléatoire à chaque lancement et un contrôle de l'en-tête `Host`.
- Tout ce qui vient de l'extérieur (preset, code, voiture reçue, réponse du serveur) est vérifié : noms de fichiers, types, tailles, valeurs.
- Une voiture reçue ne peut écrire que dans son propre dossier et seuls les types de fichiers connus sont copiés, les autres sont ignorés.
- Mise à jour installée seulement si son empreinte SHA-256 correspond à celle publiée.
- Le jeton de connexion Social ne passe jamais dans l'interface.

## 8. Format `data.acd`

En-tête optionnel de 8 octets (entier négatif au début). Puis, pour chaque fichier : longueur du nom (int32), nom (latin-1), longueur du contenu (int32), puis chaque octet `b` codé sur 4 octets : `(b + clé[i mod n]) & 0xFF`, suivi de trois zéros. La clé vient du nom du dossier de la voiture, en minuscules. Relire puis réécrire un original redonne exactement les mêmes octets.

## 9. Validation avant chaque version

- Tests automatiques du programme (`cargo test`) et compilation Windows.
- Tests de l'interface dans Chrome : tous les écrans, thèmes clair et sombre, petite et grande fenêtre, aucune erreur JavaScript.
- Chaque partie des réglages est contrôlée à l'état d'origine **et** à l'état modifié, avec capture d'écran.
- Sur un lot de vraies voitures : chaque réglage a une aide, des limites cohérentes avec sa valeur d'origine et pas de doublon.
- Fumée : écriture, relecture, puis retrait. Le fichier du mod doit revenir comme avant.
- Ce qui ne se vérifie que dans le jeu (rendu de la fumée, ressenti au volant) est testé à la main avant d'être annoncé comme bon.

## 10. Hors du projet

- Contourner la protection d'un mod ou extraire ses fichiers.
- Tricher sur un serveur public.
- Modifier le programme du jeu.
