# Journal des versions

Le texte sous chaque version est affiché dans l'app au moment de la mise à jour.
Les lignes « + » sont des ajouts, les lignes « - » des correctifs, de la sécurité ou de l'optimisation.
Une ligne « ! Mise à jour obligatoire » force l'installation automatique au démarrage de l'app.

## [2.11.29]
! Mise à jour obligatoire
- La fenêtre se rouvre au même endroit, à la même taille et sur le même écran, aussi sur un deuxième écran ou en plein écran.
- La fenêtre s'ouvre devant les autres. Relancer l'app quand elle est déjà ouverte la remet devant.
- Si l'écran où elle était est débranché, elle revient sur l'écran principal.

## [2.11.28]
! Mise à jour obligatoire
+ Page d'une voiture plus simple : un menu à gauche (moteur, freins, suspensions…) et une seule partie affichée à la fois. Pour la puissance, les chiffres et le curseur passent avant la courbe.
+ Sept thèmes au choix dans Paramètres : Origine, Noir, Graphite, Bleu nuit, Café, Clair et Sable.
+ Deux téléchargements de mods en même temps, et l'installation se fait pendant que les suivants arrivent.
+ Transferts : taille restante, vitesse et temps restant pour tout ce qui est en file.
+ Turbo : les temps de montée et de descente se lisent en secondes.
- Les flèches ▲ ▼ avancent par petits pas, calculés sur ce que la voiture accepte. Ctrl pour aller encore plus finement, Maj pour aller plus vite.
- L'écran ne clignote plus pendant un téléchargement.
- Annuler un mod en attente le retire tout de suite.
- La courbe de puissance de certains mods sortait de son cadre.

## [2.11.27]
! Mise à jour obligatoire
+ Ouverture plus rapide : la fenêtre et la liste des voitures s'affichent tout de suite, même avec des centaines de mods. L'app relit les voitures pendant ce temps.
+ Recherche, tri et changement de voiture plus fluides.
+ Social : ta liste d'amis et tes groupes s'affichent dès l'ouverture, sans attendre le serveur. La connexion démarre en même temps que l'app.
- Tu pouvais être déconnecté tout seul après un changement de mot de passe ou une reconnexion.
- Se déconnecter pendant une synchronisation pouvait te laisser connecté.
- Un message pouvait partir en double quand le serveur répondait lentement.
- Connexion lente de plusieurs secondes sur certains réseaux (IPv6 annoncée mais coupée).
- « Failed to decrypt model » dans le jeu : certains auteurs lient le modèle 3D aux réglages d'origine, comme sur la Lancia Ypsilon Rally2. L'app reconnaît ces voitures et ne laisse plus changer leurs réglages.
- Si une de ces voitures est déjà réglée, l'app propose au démarrage de la remettre d'origine. Le son, les volumes et la fumée restent modifiables.

## [2.11.26]
! Mise à jour obligatoire
+ Appliquer des réglages : l'app te demande quel preset mettre à jour, ou si tu veux en créer un autre. Un preset ne change plus tout seul.
+ Réglages : des flèches ▲ ▼ à côté de chaque chiffre pour changer la valeur au plus précis. Garde appuyé pour aller plus vite, Maj pour ×10.
+ Réglages : des chiffres plus courts et plus clairs, par exemple 85 N/mm au lieu de 85000 N/m. Laisse la souris sur une unité pour savoir ce qu'elle veut dire. La pression est aussi donnée en bar.
- Voiture très modifiée : le menu de réglages du jeu s'élargit tout seul quand tu appliques. Plus de liste d'avertissements à régler à la main, et le jeu garde bien tes valeurs.
- Les notifications ne restent plus bloquées à l'écran.
- Carrossage remis d'origine : la plage du menu du jeu revient aussi à celle du mod.
- Valeurs vides ou illisibles dans certains mods : ces réglages ne s'affichent plus, au lieu d'écrire n'importe quoi.
- Le bonnet de Noël est rangé jusqu'à l'année prochaine.

## [2.11.25]
! Mise à jour obligatoire
+ Mettre à jour un mod : tu choisis d'envoyer, ou d'installer, seulement ce qui a changé. Quelques Ko au lieu de toute la map.
+ Mods d'un groupe : quand ta version d'une map ou d'une voiture a changé, par exemple dans Content Manager, l'app te propose de l'envoyer au groupe au lieu d'installer l'ancienne.
+ Voiture livrée sans son : c'est indiqué sur sa carte, avec « Mettre un son… ». L'app te propose d'abord ceux qui lui vont.
+ Partager une voiture livrée sans son : tu peux joindre celui que tu lui as mis.
+ Voiture mise en ligne sans son par erreur : « Mettre à jour… » accepte de la renvoyer complète, et tes potes peuvent la réinstaller.
- Enlever le seul son d'une voiture ne la rend plus muette sans prévenir. L'app te propose d'en mettre un autre.

## [2.11.24]
! Mise à jour obligatoire
+ Mods d'un groupe : tu peux partager un preset, comme une voiture ou un son. Tu dis pour quelle voiture il est prévu, ou tu laisses chacun choisir.
+ Voiture déjà dans le groupe : « Ajouter un preset… » dans ses actions, sans renvoyer la voiture. Sa carte montre les presets faits pour elle.
+ « Mettre sur une voiture… » télécharge le preset, ouvre la voiture et montre ce qui va changer. Rien ne s'applique tout seul.
+ Envois et téléchargements des mods plus rapides, et jusqu'à 3 en même temps par joueur.
+ Ton serveur : l'app prévient quand il a plus de voitures que la map n'a de places de départ, et lesquelles seront mal placées.
- Envoyer un preset ou une voiture : ton son n'est plus joint d'office. Il part seulement si tu coches la case.

## [2.11.23]
! Mise à jour obligatoire
+ Mettre un son sur une voiture : l'app te conseille d'abord les voitures du même modèle, ou de la même marque. Les autres sont en dessous.
+ Sons d'un groupe : tu peux conseiller les voitures qui vont avec un son, à l'ajout ou plus tard. Tes potes les voient en premier, avec ton pseudo.
+ Sons : un bouton « Enlever » remet le son d'origine, sur le mod, dans la voiture ou avec un clic droit.
+ « Mes sons » : les sons qui vont à la voiture ouverte sont en haut.
- Une voiture avec un son ajouté est toujours marquée « modifié », même avec un dossier data ouvert.

## [2.11.22]
! Mise à jour obligatoire
+ « Mods » est dans la barre de gauche si tu as accès aux mods d'un groupe. Un clic et tu y es, avec un point quand il y a du nouveau.

## [2.11.21]
! Mise à jour obligatoire
+ Antipatinage et ABS : les niveaux que tu changes en roulant sont dans les réglages, jusqu'à 12 et plus. Règle chacun, change leur nombre, ou ajoutes-en à une voiture qui n'en a pas.
- Fichiers : une ligne sans valeur se remplit au bon endroit, sans décaler la suite du fichier.
- Les curseurs ne rétrécissent plus quand tu agrandis la fenêtre : ils prennent toute la largeur, dans les réglages, la puissance et les volumes du son.

## [2.11.20]
! Mise à jour obligatoire
+ Serveurs : « Qui peut entrer » vérifie chaque joueur en direct. L'hôte voit qui serait refusé, avec quelle voiture, et pourquoi : preset différent, autre version, fichier manquant.
+ Sur le serveur d'un pote, l'app te dit avant d'entrer ce qui te ferait refuser, avec un bouton pour le régler : remettre d'origine, envoyer ton preset ou installer sa version.
+ Presets : une voiture sans réglage peut être enregistrée et envoyée telle quelle, même avec un dossier data ouvert. L'app crée son data.acd toute seule, comme « Pack data » dans Content Manager.
+ Mods d'un groupe : quand tu ajoutes une voiture, tu choisis d'y joindre un de tes presets ou non. Il arrive dans la liste de tes potes, sans être appliqué tout seul.
+ Mods d'un groupe : les sons aussi. Dépose le zip d'un son, tes potes l'installent et choisissent la voiture qui le reçoit.
+ Checksum failed : entre amis d'un groupe, plus de code à coller, l'app compare toute seule. S'il manque le data.acd d'une voiture, un bouton le refait.
+ « Checksum failed ? » est maintenant sur la page de chaque serveur, dans l'onglet Serveurs. Plus besoin de passer par les paramètres.
- Un preset qui contient la voiture de l'auteur s'installe même si ta version du mod est différente. Il n'est plus refusé.
- Un preset reçu sur une voiture au dossier data ouvert reste bien appliqué après un redémarrage de l'app.
- Checksum failed : l'app ne dit plus « Tout est identique » à l'hôte quand elle n'a comparé que son jeu et son serveur, sans ses potes.
- Checksum failed : quand une voiture est remplacée par une version sans data.acd, l'app repère l'ancien fichier resté sur ton serveur et l'enlève avec « Corriger ». Elle ne demande plus de réinstaller la voiture pour rien.

## [2.11.19]
! Mise à jour obligatoire
+ Serveurs : ceux que tes potes partagent s'affichent même éteints, avec la map, les voitures et ce qui te manque.
+ S'il te manque des mods déjà partagés dans un de tes groupes, l'app propose de les installer d'un coup.
+ Serveurs : « Qui est prêt » montre à l'hôte qui a tous les mods, et qui il en manque.
+ Création de compte : chaque case dit ce qui va et ce qui ne va pas.
+ « Tout annuler » : arrête tous les transferts d'un coup, dans Transferts, dans l'onglet Mods et sur la page d'un serveur.
- Mods : « Mettre à jour » ne s'affiche plus quand tu as déjà la bonne version, même s'il reste des fichiers d'une ancienne dans le dossier. Et si l'app se trompe, un bouton « J'ai déjà la bonne version ».
- Messages : les groupes sont en haut, dans leur propre partie, séparés des discussions avec tes amis.
- Checksum failed après la mise à jour d'une map : l'app repère les anciens fichiers restés sur ton serveur, même sur un autre tracé, et les corrige en un clic.
- Checksum failed : l'app ne dit plus « Tout est identique » quand des voitures n'ont pas été comparées. Elle en compare plus, et nomme celles qu'elle n'a pas pu vérifier.
- Création de compte : les essais ratés ne bloquent plus avec « trop de comptes créés ».
- Serveurs : plus de « mods pas partagés » en orange, qui faisait croire qu'il te manquait des mods. Un bouton « Partager les mods… » le remplace, et demande avant d'envoyer.

## [2.11.18]
! Mise à jour obligatoire
+ Mods d'un groupe : un bouton « ⋯ » sur chaque mod, avec toutes les actions. Le clic droit ouvre le même menu.
+ « Mettre à jour… » : chaque membre qui peut ajouter des mods peut mettre une version plus récente en ligne, depuis son jeu ou depuis un zip.
+ Sur chaque mod : sa version, qui l'a mis à jour, et quand. L'alerte le dit aussi.
+ Une note sur un mod, en l'ajoutant ou plus tard : « à installer pour le serveur », « ajout de poteaux »…
+ Quand tu installes un mod à la place d'une autre version, l'app garde une copie de l'ancienne. Clic droit dans l'onglet Mods pour l'ouvrir.
+ Téléchargements plus rapides.
- « Installer » installe, c'est tout : plus de choix pour remplacer la version du groupe au même endroit.
- « Tout cocher » n'ajoute que les mods qui ne sont pas encore dans le groupe.
- Tailles écrites avec une virgule, textes plus clairs.

## [2.11.16]
! Mise à jour obligatoire
+ Liste des voitures : les filtres Toutes, Modifiées, Kunos, Mods et ★ sont toujours affichés en haut.
- Plus d'étiquette « Kunos » sur chaque ligne de la liste : le nom des voitures a plus de place.

## [2.11.15]
! Mise à jour obligatoire
+ Clic droit : l'app a son propre menu. Sur une voiture ou une map : l'ouvrir, ouvrir son dossier, l'envoyer, la mettre en favori. Il marche aussi sur les mods d'un groupe, les discussions, les messages et les presets.
+ Clic droit dans un champ de texte : couper, copier, coller.
- Le menu du navigateur (imprimer, enregistrer sous…) et ses raccourcis ne s'ouvrent plus. F5 actualise la liste des voitures.
- « Chargement… » restait parfois bloqué quand plusieurs choses se chargeaient en même temps.

## [2.11.14]
! Mise à jour obligatoire
- Réglages : la phrase « Conseillé … » est centrée sous la partie verte du trait.

## [2.11.13]
! Mise à jour obligatoire
+ Mods d'un groupe : quand un pote met à jour une voiture ou une map, tu es prévenu avec son nom, même si l'app était fermée à ce moment-là.
+ Bouton « Mettre à jour » sur les mods que tu as dans une autre version, et « Tout mettre à jour » s'il y en a plusieurs. Ta version est gardée de côté.
+ Trop de téléchargements en même temps : une petite fenêtre te dit que tu es dans la file d'attente, puis ça démarre tout seul.
- Mods : une map dont seuls les fichiers de config ont changé, ou une voiture dont seul le modèle 3D a changé, est bien vue comme une nouvelle version.
- Un téléchargement coupé reprend où il en était, aussi pour une voiture reçue d'un pote.
- Un joueur qui télécharge beaucoup ne bloque plus la file pour les autres.
- Cliquer sur l'alerte d'un nouveau mod ouvre bien les mods du groupe, avec le bon onglet à gauche.
- Serveur occupé : l'app n'insiste plus sans fin, elle te le dit.

## [2.11.12]
! Mise à jour obligatoire
+ Serveurs : l'onglet montre maintenant les vrais serveurs de jeu, allumés ou éteints, avec la map, les joueurs et les mods qu'il faut. Les voitures et les maps à partager restent dans chaque groupe, onglet « Mods ».
+ Radmin VPN et Hamachi : l'app trouve ton adresse toute seule. Si un pote a oublié d'allumer son VPN, elle le lui dit.
+ Tu choisis quels groupes voient tes serveurs, et tu partages d'un clic les mods qui manquent.
+ Ajouter des mods : un zip peut aussi s'installer dans ton jeu, en même temps ou tout seul. Si tu as déjà le mod, il est mis à jour et l'ancienne version est gardée.
- Ajouter des mods : la taille affichée est celle du zip, comme dans Windows. Déposer deux fois le même zip ne le rouvre plus.
- Un groupe qui a de nouveaux mods a un point dans la liste des discussions.

## [2.11.11]
! Mise à jour obligatoire
+ Serveurs : l'app voit toute seule quand un serveur de jeu est allumé. La map, les joueurs, ce qui te manque et le bouton « Rejoindre » s'affichent en haut des mods.
+ Tu lances ton serveur : tu choisis de le montrer à ton groupe, ensuite c'est automatique. Quand tu le coupes, il disparaît.
+ Les mods du serveur allumé sont à part. Tu peux partager tous les autres, même sans rapport avec un serveur.
- Serveurs : un mod déjà vu ne repasse plus en « Nouveau » à chaque ouverture de l'app.

## [2.11.10]
! Mise à jour obligatoire
+ Serveurs › Ajouter des mods : importe un zip ou un 7z, avec une ou plusieurs voitures et maps dedans. Tu peux aussi le déposer directement dans la fenêtre.
+ Pas besoin d'installer le mod dans ton jeu pour le mettre sur le serveur.
- Réglages : la colonne de gauche tient toujours dans la fenêtre. Toutes les parties se voient d'un coup, même sur un petit écran.
- Réglages : la molette fait défiler le côté où est la souris.
- La courbe de puissance n'est plus écrasée sur un petit écran.

## [2.11.9]
! Mise à jour obligatoire
+ Social › Serveurs : chaque groupe a son drive de mods. Tout le monde y met ses voitures et ses maps, et les autres les installent d'un clic.
+ L'app lit chaque mod : nom, image, taille, qui l'a ajouté et depuis quand. Elle montre ceux qui te manquent et ceux que tu as dans une autre version.
+ « Tout installer » : télécharge d'un coup tout ce qui te manque.
+ Passe la souris sur une barre : la valeur s'affiche au-dessus, avec « origine », « maximum » ou « hors conseillé ».
+ Le minimum et le maximum sont écrits sous chaque barre.
+ « Kunos » ou « Mod » à côté du nom de chaque voiture. Tape « kunos » dans la recherche pour ne voir que les voitures du jeu.
- Serveur coupé ou revenu : Social se met à jour tout seul.
- Le conseil en orange est sous la barre, à sa place, et ne décale plus les réglages.
- Répartition des freins : la zone conseillée et les limites se voient sur la barre.
- Les barres s'attrapent plus facilement.
- Signaler : la zone de texte a une taille maximum et le bouton Envoyer reste visible.

## [2.11.8]
! Mise à jour obligatoire
+ Un preset se crée tout seul pour chaque voiture que tu règles, et suit tes derniers réglages.
+ « Mettre à jour » un preset garde l'ancienne version : un clic sur « Version d'avant » pour y revenir avant d'appliquer.
+ Envoie ton son avec la voiture ou le preset : il se met tout seul chez ton ami, qui peut revenir à celui du mod.
+ Accélérations en 2D, tout de suite : clique sur « 0 à 100 » en haut d'une voiture.
- « Remettre d'origine » enlève aussi le son, les volumes et la fumée.
- Onglet Presets plus simple : seulement ceux de la voiture ouverte.
- Voiture envoyée à un ami et à son groupe en même temps : visible et téléchargeable dans les deux discussions.
- Livrées : les styles tout prêts sont retirés, et choisir une livrée ne change plus d'onglet.
- L'onglet Test 400 m est retiré.

## [2.11.7]
! Mise à jour obligatoire
+ Expérimental : change le son de chaque voiture. Dépose le zip, le 7z ou le rar du mod, l'app l'adapte et l'installe toute seule.
+ Prends le son d'une autre voiture, ou un son déjà ajouté dans « Mes sons ».
+ Un son téléchargé est repéré dans tes téléchargements, avec un bouton pour l'installer.
+ Son du dehors ou du cockpit partout, au choix.
+ Volume de chaque bruit, voiture par voiture : moteur, turbo, pétarades, transmission, pneus, vent… (Custom Shaders Patch)
+ Pétarades : rares, souvent, tout le temps, ou réglées à la main.
+ Le son des voitures protégées se change aussi. Le son d'origine revient en un clic.

## [2.11.6]
! Mise à jour obligatoire
- Petite fenêtre : bandeau et barre du bas lisibles, et un clic sur une partie de la voiture descend jusqu'à ses réglages.
- Une installation de voiture interrompue ne laisse plus de dossier à moitié copié.
- Discussion : les boutons d'une voiture reçue répondent toujours, même pendant un transfert.
- Envoi à plusieurs : un seul message à la fin, et le délai entre deux envois ne bloque plus les autres personnes.
- Test 400 m : la 3D se ferme bien quand tu quittes l'onglet et suit la taille de la fenêtre.
- Recherche d'un réglage : plus de titres vides.

## [2.11.5]
! Mise à jour obligatoire
+ Onglet « Presets » : tous tes presets au même endroit, à charger, envoyer, renommer ou supprimer, un par un ou par lot.
+ Un preset est reconnu même si la voiture a un autre nom chez toi (« R5 Peugeot 208 » et « Peugeot 208 R5 »). Il s'affiche sur la bonne voiture et s'installe dessus.
+ Preset reçu : bouton « Télécharger », et « Télécharger la voiture » si tu ne l'as pas.
+ Envoi à plusieurs amis et à des groupes en une fois, pour les voitures comme pour les presets.
+ Test 400 m en 3D avec les vraies voitures.
+ Livrées : styles tout prêts montrés sur ta voiture, et nouveaux décors (diagonales, damier, dégradé, bas de caisse).
- Une voiture reçue ne se perd plus : elle reste dans la discussion avec son état, et un échec se réessaie. Un fichier inconnu ne bloque plus la réception.
- Envoyer deux fois le même preset ne crée plus de copies. Un bouton supprime les doublons déjà là.
- Longueurs en millimètres, répartitions et blocages en %.
- Réglages : pneus avant et arrière ensemble, pareil pour les freins. Pneus et hauteur ne sont plus dans Voiture 3D.
- Couleurs d'origine de l'app. « Extras » redevient « Expérimental ».
- Discussion : les voitures envoyées sont à leur place, plus tout en haut.
- La touche Échap ferme toutes les fenêtres.

## [2.11.4]
! Mise à jour obligatoire
+ Bouton « Signaler » : écris ton bug, ton avis ou ton idée, ajoute des fichiers ou des captures. Connecté dans Social, il part directement ; sinon l'app crée un fichier à transmettre.
+ Assistant : 16 nouveaux objectifs (Circuit, Route de montagne, Départ arrêté, Facile à conduire, Endurance, Stance, Plus de turbo, Boîte plus rapide, Tourne mieux, Plus d'appui…), rangés par thème.
+ Réglages : l'image ou la 3D de la voiture se réduit ou se masque, et l'app garde ton choix.
- « Checksum failed ? » : le code collé ne s'efface plus tout seul.
- Assistant : les pièces que la voiture n'a pas sont ignorées sans message technique.

## [2.11.3]
! Mise à jour obligatoire
+ Freins : ABS, disques qui rougissent, température, répartition réglable en roulant.
+ Nouvelles parties Aéro et Direction.
+ Moteur : frein moteur, temps de réponse du turbo, seuils de casse. Transmission : temps de passage, embrayage, antipatinage.
+ Suspensions, voie, pression idéale des pneus, essence : d'autres réglages, tous expliqués.
+ Fumée : couleur, durée du nuage et côté de sortie.
+ L'app prévient si l'embrayage va patiner ou si le moteur va casser.
- La fumée ne disparaît plus en roulant. Les voitures déjà réglées sont corrigées toutes seules : relance le jeu.
- Liste des parties plus lisible, avec le nombre de réglages modifiés.
- Étiquettes géantes sur la voiture 3D corrigées. Plus de neige derrière les réglages.
- 4 roues motrices : l'app règle le bon différentiel.
- Un preset adaptable garde bien les options coupées, comme l'ABS.

## [2.11.2]
! Mise à jour obligatoire
+ Réglages : clique sur une partie de ta voiture (moteur, suspensions, pneus, freins…), ses réglages s'affichent à côté.
+ Test 400 m avec les photos de tes voitures et la liste de ce que tu as changé.
+ Les voitures modifiées sont marquées « modifié » dans la liste.
- Réglages rangés par partie de la voiture.
- Noms plus simples : Réglages, Assistant, Social.

## [2.11.1]
! Mise à jour obligatoire
+ Thème de Noël : couleurs, lumières et neige.
+ Chaque « ? » explique le réglage : ce qui change si tu montes ou si tu baisses, un conseil, et les valeurs conseillées pour ta voiture.
+ Objectifs : l'intensité conseillée pour ta voiture est affichée, et un réglage ne dépasse plus ses limites.
- Interface allégée. Duel, bannière et schéma retirés.
- Studio 3D masqué sur les voitures protégées.
- Annuler un envoi de voiture à la toute fin marche maintenant.

## [2.11.0]
! Mise à jour obligatoire
+ Nouvelle interface, avec une ambiance de Noël.
+ Studio 3D : ta voiture, ses livrées, ses pneus et sa posture. Crée tes propres livrées.
+ Duel : ta version contre l'origine ou contre une autre voiture.
- Corrections et optimisations.

## [2.10.3]
! Mise à jour obligatoire
+ Limites adaptées à chaque voiture : suspensions, moteur, poids, freins et pneus ont un curseur calculé sur les fichiers d'origine de la voiture. Vert : conseillé, orange : un peu loin, rouge : trop, avec ce que ça fait.
+ Carte « Menu de réglages du jeu » : montre les réglages du jeu qui vont beaucoup trop loin sur certains mods, et les resserre en un clic.
+ Presets : charge un preset, change ce que tu veux, puis « Mettre à jour » pour l'enregistrer sur le même. Bouton « Remplacer » sur chaque preset de la voiture.
+ Pneus · chauffe : baisse la chaleur créée quand ça glisse, avec « Adapter à la puissance » quand tu ajoutes des chevaux. Aussi dans l'Assistant.
+ Pression des pneus à froid, avant et arrière, avec la pression idéale de la voiture.
+ Mises à jour obligatoires : quand une version corrige des bugs importants, elle se télécharge, s'installe et redémarre l'app toute seule.
+ Prévient si les ressorts sont durcis sans les amortisseurs.
- Pneus : les réglages de grip (et « Plus de grip », « Drift ») touchaient la mauvaise gomme sur beaucoup de voitures, donc rien ne changeait en jeu. Ils valent maintenant pour toutes les gommes.
- Assistant et presets d'une autre voiture : quand une valeur sortait du menu de réglages du jeu, le jeu la rabotait. Le menu suit maintenant.
- Amis : en se connectant juste après le lancement, l'app pouvait réafficher l'écran de connexion alors que c'était bon.
- Calculs beaucoup plus rapides à l'ouverture d'une voiture et dans l'Assistant.
- Envoyer un preset à un ami marche aussi pour les voitures aux gros fichiers (RS3, 488 GT3, 208 Rally4…) : avant, « preset invalide ou trop gros ».

## [2.10.2]
+ « Checksum failed ? » sur l'accueil : l'app compare tes fichiers avec ceux de ton serveur (voitures, map, fichiers du jeu), montre lequel bloque et quoi faire. Un bouton met tes fichiers sur le serveur.
+ Ton pote est refusé ? Envoie-lui le code de vérification : il le colle et voit ce qui est différent chez lui.
+ Comparaison avec un ami : bouton « Rafraîchir » qui relit tes voitures et reprend la liste de ton pote.
- Les voitures protégées (illisibles par l'app) sont comparées aussi : avant, elles passaient pour manquantes chez l'un des deux.
- « Envoyer mes réglages » marche aussi pour les voitures au nom long : avant, l'envoi échouait avec « fichier introuvable » et laissait un preset en trop dans ta liste (il est retiré tout seul au prochain envoi).
- Les boutons d'envoi n'affichent « Envoyé » que si c'est vraiment parti. Sinon tu peux recliquer.

## [2.10.1]
+ Bouton « Remettre la puissance d'origine » à côté de la courbe, et « ↺ Origine » sur chaque carte modifiée (Turbo, Transmission, Suspensions…). Le reste de tes réglages est gardé.

## [2.10.0]
+ Onglet « Expérimental » à côté de Presets : rupteur (doux, d'origine ou hard cut), boost par rapport et fumée noire pour les diesels.
+ Boost par rapport : « Origine » par défaut (rien ne change), ou « Activé » pour régler la pression du turbo vitesse par vitesse, avec des profils « Progressif » et « Très progressif ».
+ Turbo : l'app lit si le moteur est atmo ou turbo. Ajoute, règle ou retire un turbo en deux clics. « Moteur » s'affiche en haut de la voiture.
+ Version différente expliquée : « mod différent » ou « même mod, réglages différents », avec le bon bouton pour demander ou envoyer.
+ Les fonctions en ligne demandent une version récente de l'app : sinon un écran « Mise à jour nécessaire » s'affiche.
- La pression du turbo agit aussi sur les mods qui ont leur propre contrôleur de turbo : avant, le curseur n'y changeait rien en jeu.
- Un turbo ajouté donne exactement le même fichier par un preset qu'à la main : plus de fausse « version différente ».
- Pression affichée juste sur les bi-turbos et les turbos limités par la wastegate.
- Annuler un envoi marche tout de suite, même pendant la préparation ou l'envoi d'un gros fichier. La barre ne se fige plus sur les gros fichiers.
- Un message reçu n'efface plus celui que tu es en train d'écrire.
- Ta collection se met à jour chez tes potes dès que tu appliques un réglage, remets d'origine ou installes une voiture.
- Renvoyer la même voiture affiche bien la notification et la fenêtre de choix.
- Une voiture mise de côté avec « Plus tard » n'est pas retéléchargée, et son transfert peut être annulé.

## [2.9.0]
+ Comparaison avec un ami : « Demander sa version » et « Envoyer ma version » sur les voitures en version différente, « Demander » ou « Envoyer » sur celles que l'un des deux n'a pas.
+ « Remplacer ma version » quand tu reçois une voiture que tu as déjà. Ton ancienne version est gardée de côté dans le dossier de l'app.
+ Serveur partagé : la map est vérifiée (il l'a ou pas), et un bouton « Rejoindre dans Content Manager » apparaît si tu donnes l'adresse du serveur.
- « Version différente » plus fiable : la version d'origine et la version avec réglages appliqués sont comparées toutes les deux, donc deux potes avec la même voiture et le même preset ne sont plus vus comme différents.

## [2.8.1]
- Fenêtre de partage d'un preset simplifiée : un ami et « Envoyer », ou « Télécharger le fichier » et « Copier le code ».

## [2.8.0]
+ Notifications discrètes, sans son, quand un ami t'écrit, t'envoie une voiture ou t'ajoute. Elles disparaissent toutes seules, une croix permet de les fermer, et un clic ouvre la discussion. Désactivables dans Paramètres.
+ En exportant un preset, tu peux l'envoyer directement à un ami.
- Transmission (propulsion, traction, 4 roues motrices) déplacée dans l'onglet Réglages. Un clic sur « Transmission » en haut de la voiture y mène directement.

## [2.7.0]
+ Partage de serveur : choisis un de tes serveurs (Content Manager) dans « Partager… », en privé ou dans un groupe. Chacun voit les voitures et presets qui lui manquent ou dont la version diffère, avec « Demander » ou « Envoyer ».
+ Voitures reçues : une fenêtre demande où la mettre une fois le téléchargement fini (installer dans AC, dossier préféré ou autre dossier). Choix par défaut dans Paramètres.
+ Supprimer un de ses messages (pour tout le monde), vider une discussion privée, et vider l'historique d'un groupe pour son créateur.
+ En envoyant une voiture, option pour joindre tes presets de cette voiture.
+ Tu vois l'envoi de ton pote avancer en direct, et la file d'attente quand le serveur est occupé.
- Une voiture est toujours envoyée d'origine, même si tes réglages sont appliqués.
- Transferts : temps écoulé et restant affichés, progression fluide pendant l'envoi, reprise automatique si la connexion se fige, étape de vérification visible.
- Plusieurs transferts en même temps passent en file d'attente pour ne pas saturer le serveur.

## [2.6.0]
+ Amis jusqu'à 10 fois plus rapides : l'app passe par un relais Cloudflare à La Réunion quand le serveur le propose, et revient toute seule sur l'adresse habituelle s'il ne répond plus.
- Envois et réceptions de voitures plus rapides par le même chemin, avec reprise automatique sur l'adresse habituelle en cas de coupure.

## [2.5.2]

## [2.5.1]
+ Gestionnaire de presets : tous tes presets rangés par voiture, recherche, export et suppression en lot.
+ Sur chaque voiture, ses presets d'abord. Ceux créés sur d'autres voitures sont rangés à part, et ceux en valeurs exactes n'y apparaissent plus.
- Les valeurs adaptées d'un preset sont arrondies proprement (7106 tr/min au lieu de 7106.060606).
- Amis beaucoup plus réactifs : la connexion au serveur reste ouverte au lieu d'être refaite à chaque action.

## [2.5.0]
+ Tout arrive en direct : messages, demandes d'ami, envois de voitures. Plus besoin d'attendre ou de recharger.
+ Envoyer une voiture se fait en un clic : choisis ton pote, il clique sur « Installer ». Plus de double validation.
+ Choix des voitures à envoyer avec leurs images, voitures et presets dans la même fenêtre.
+ Comparaison des collections avec les images des voitures, et bouton « Demander » sur celles que ton pote a et pas toi.
+ Profil public ou privé : un bouton dans « Mon compte ». Tes stats AC se mettent à jour toutes seules.
+ « Mon compte » refait : profil en haut, changement de pseudo et de mot de passe dans des fenêtres simples.
- Ton message s'affiche tout de suite quand tu l'envoies.
- Un envoi interrompu peut être repris au lieu de rester bloqué. L'étape de vérification après l'envoi est affichée.
- Un mauvais mot de passe ne te déconnecte plus.

## [2.4.1]

## [2.4.0]
+ Tu peux changer de pseudo dans « Mon compte » (une fois tous les 7 jours). Tes amis, messages et groupes suivent.
+ Sur le profil d'un ami : bouton pour voir sa liste de voitures et comparer avec la tienne.
+ Si un ami cache sa liste, tu peux lui demander à la voir : il accepte en un clic dans la discussion.

## [2.3.0]
+ Amis : nouvel onglet Messages avec toutes tes discussions (privées et groupes) triées par dernier message, avec aperçu et non-lus. L'onglet Amis regroupe l'ajout et les demandes.
+ Bouton « Envoyer à un ami » sur la page de chaque voiture.
- Un message ou un preset ne peut plus apparaître en double.
- Connexion et ouverture des Amis bien plus rapides : une seule requête, plus de liste qui bouge après quelques secondes.

## [2.2.0]
+ Envoi de voitures entre amis : propose des voitures et des presets, ton pote demande ce qu'il veut, tu acceptes et l'envoi part tout seul.
+ Réception : installer directement dans AC ou enregistrer le zip où tu veux. Le fichier est supprimé du serveur dès qu'il est reçu.
+ Nouvel onglet Transferts : envois et réceptions en cours avec vitesse et temps restant, annulation, envois en attente et historique.
+ Groupes : crée un groupe, invite tes amis (ils doivent accepter), discute et partagez des presets.
- Envoi et réception reprennent tout seuls après une coupure de connexion. Le zip est vérifié avant installation.

## [2.1.0]
+ Nouveau : les Amis (facultatif). Crée un compte avec un pseudo, ajoute tes potes par pseudo ou avec leur code ami.
+ Profil : voiture préférée, bio et stats Assetto Corsa (records perso, circuits roulés). Chaque bloc peut être masqué.
+ Compare ta collection avec celle d'un ami : voitures et maps en commun, versions différentes (refusées sur un serveur), ce qu'il a et pas toi.
+ Discussion privée avec partage de presets : ton pote les installe en un clic.
+ Confidentialité réglable en général et ami par ami. Possibilité de ne pas apparaître dans la recherche.
+ Code de récupération donné à la création du compte, en cas de mot de passe oublié.
+ Bouton tout à gauche (ou Ctrl+B) pour masquer la liste des voitures : la page prend toute la largeur.
- Si le serveur d'amis est éteint, l'app marche normalement et affiche les dernières infos connues.

## [2.0.8]
+ Nouvelle carte « Transmission » dans l'Assistant : passe une voiture en propulsion, traction ou 4 roues motrices. Le différentiel et les barres antiroulis sont adaptés tout seuls pour qu'elle reste conduisible.
+ 4 roues motrices : répartition du couple réglable de 20 à 60 % à l'avant. Sur une voiture déjà en 4x4, la carte change seulement la répartition.
+ Les réglages 4x4 (répartition, différentiels avant, central et arrière) apparaissent dans l'onglet Réglages des voitures concernées.
+ Le bandeau de la voiture affiche la transmission modifiée.
+ Après chaque mise à jour, une petite fenêtre montre les nouveautés. Le détail complet reste dans Paramètres › Autres versions. On peut la passer, ou la désactiver (« Ne plus afficher » ou dans Paramètres).
- Plus de fausse alerte « faute de frappe » quand la précharge d'un différentiel passe à 0.

## [2.0.7]
- Assistant et presets : après « Ajouter à mes réglages », on reste sur l'onglet en cours. Un point sur l'onglet Réglages signale ce qui n'est pas encore appliqué.
- Plus aucun script PowerShell ni commande cachée : les raccourcis sont créés directement par Windows. Ces scripts faisaient passer l'app pour un virus auprès de certains antivirus.
- Mises à jour : l'empreinte SHA-256 publiée est désormais obligatoire avant d'installer une version.
- Désinstallation : supprime les raccourcis et ouvre le dossier du programme à effacer, au lieu de lancer une commande d'effacement en arrière-plan.
- Le .exe indique son éditeur et l'adresse de son code source.

## [2.0.6]
- La fenêtre s'adapte à l'écran au premier lancement (plein écran sur les petits écrans) et retient sa taille et sa position.
- Après une mise à jour, les raccourcis et l'icône Windows se mettent à jour tout seuls.

## [2.0.5]
- Nouveau logo.

## [2.0.4]
- Nouvel accueil : toutes les voitures en grandes vignettes, avec recherche et filtres. On y revient par le bouton « Accueil » ou le logo.
- Fenêtre d'import refaite : zone où glisser le fichier, aperçu de la voiture concernée, code en option.

## [2.0.3] - 2026-12-18

- Bouton « Tout remettre d'origine » en haut de la liste dès qu'une voiture est modifiée.
- Présentation au premier lancement (on peut la passer, et la revoir depuis l'aide).
- Mises à jour : la dernière version est toujours proposée, même juste après sa publication.

## [2.0.2] - 2026-12-18

- Carrossage : nouvelle carte « Géométrie » (carrossage et pincement avant / arrière). La plage réglable dans le menu Réglages du jeu suit automatiquement.
- Nouvelle carte de l'Assistant « Plus de carrossage ».
- Avertissements seulement pour les valeurs vraiment extrêmes (passer de 300 à 500 ch n'en déclenche plus).

## [2.0.1] - 2026-12-18

- Changement d'onglet plus doux : l'animation d'ouverture ne se rejoue plus à chaque clic.
- Les chiffres et la liste ne clignotent plus pendant la saisie.
- Bouton « Paramètres » plus visible, avec une vraie roue crantée.

## [2.0.0] - 2026-12-18

- Nouvelle version : un seul fichier .exe, plus besoin de Python.
- Fenêtre native, démarrage plus rapide, une seule instance à la fois.
- Nouvelle interface : nouvelles couleurs, animations, barre du haut simplifiée, raccourcis Ctrl+F et Ctrl+S.
- Mises à jour intégrées : vérification au démarrage, menu de version en bas à gauche, retour à une version précédente.
- Presets : le data.acd exact est inclus, ton pote obtient la même voiture même avec une autre version du mod.
- Code serveur sous chaque voiture pour vérifier le checksum avant de rejoindre un serveur.
- Installation automatique au premier lancement, désinstallation depuis les paramètres.
- Tes presets, réglages et sauvegardes de la version 1.x sont repris tels quels.
