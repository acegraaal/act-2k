# AC Car Tuner

Outil Windows pour modifier la physique des voitures d'**Assetto Corsa** : puissance, poids, suspensions, pneus, freins, boîte. On règle, on applique, on peut toujours revenir à l'origine.

- **Assistant** : réglages tout faits (rabaisser, plus de grip, drift…) avec une jauge d'intensité.
- **Réglages** : les valeurs principales et la courbe de couple / puissance.
- **Avancé** : tous les fichiers de la voiture (`.ini`, `.lut`).
- **Presets** : sauvegarder, exporter, importer. Un preset embarque le `data.acd` exact : tes potes obtiennent la même voiture que toi, au checksum près.
- **Serveur privé** : un « code » affiché sous chaque voiture permet de vérifier que toi, tes potes et le serveur avez le même fichier.
- **Serveurs publics** : un interrupteur remet toutes tes voitures d'origine, et les remet tunées ensuite.
- **Mises à jour** : vérification au démarrage et depuis le menu de version, en bas à gauche. Retour à une version précédente possible.

## Installation

1. Télécharge `AC-Car-Tuner.exe` dans la dernière [release](../../releases/latest).
2. Lance-le. Au premier lancement, il s'installe dans `%LOCALAPPDATA%\Programs\AC Car Tuner` et crée les raccourcis Bureau et menu Démarrer.

Windows peut afficher « Windows a protégé votre ordinateur » : le programme n'est pas signé. Clique sur *Informations complémentaires*, puis *Exécuter quand même*.

L'interface utilise WebView2, déjà présent sur Windows 10 et 11. S'il manque, l'app s'ouvre dans Edge.

## Sécurité des fichiers du jeu

- Le `data.acd` d'origine n'est jamais supprimé. Il est renommé en `data.acd.accartuner` et une copie est gardée dans `%APPDATA%\ACCarTuner\backups`.
- « Remettre d'origine » enlève tout ce que l'app a écrit.
- Les voitures protégées (illisibles) ne sont jamais touchées.
- L'interface n'est servie que sur `127.0.0.1`, avec un jeton différent à chaque lancement.

## Compiler

Il faut [Rust](https://rustup.rs) (stable).

```
cargo build --release
```

Le `.exe` est dans `target\release\ac-car-tuner.exe`. Pour tester sans fenêtre (Linux ou Windows) :

```
cargo run -- --no-window --port 8800 --ac-path "C:\...\assettocorsa" --data-dir .\test-data
```

puis ouvrir `http://127.0.0.1:8800`.

Options : `--no-window`, `--port N`, `--ac-path DOSSIER`, `--data-dir DOSSIER`, `--portable` (ne s'installe pas), `--reset-all` (remet toutes les voitures d'origine puis quitte).

## Publier une version

1. Monte `version` dans `Cargo.toml` (par exemple `2.0.1`).
2. Ajoute une section `## [2.0.1]` en haut de `CHANGELOG.md` : c'est le patch note affiché dans l'app.
3. Pousse un tag du même numéro :

```
git commit -am "Version 2.0.1"
git tag v2.0.1
git push && git push --tags
```

GitHub Actions compile le `.exe`, calcule son empreinte SHA-256 et publie la release. Les apps installées la proposent au démarrage suivant. Le dépôt GitHub est inscrit dans le `.exe` à la compilation (variable `ACCT_REPO`, remplie automatiquement par le workflow) : rien à configurer.

## Organisation du code

| Fichier | Rôle |
|---|---|
| `src/core.rs` | format `data.acd`, fichiers `.ini` / `.lut`, réglages, cartes de l'Assistant, presets |
| `src/car.rs` | voitures, sauvegardes, appliquer / remettre d'origine, serveur |
| `src/api.rs` | les actions appelées par l'interface |
| `src/update.rs` | mises à jour via les releases GitHub |
| `src/platform.rs` | installation, raccourcis, fenêtre Windows |
| `src/main.rs` | serveur local et démarrage |
| `ui/index.html` | l'interface (HTML/CSS/JS, sans dépendance) |

Le détail du fonctionnement attendu est dans [docs/CAHIER_DES_CHARGES.md](docs/CAHIER_DES_CHARGES.md).

## Licence

MIT. Assetto Corsa est une marque de Kunos Simulazioni. Ce projet n'y est pas affilié.
