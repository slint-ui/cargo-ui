# Cargo UI

[English documentation](README.md)

Cargo UI est une application de bureau écrite en Rust et Slint. Elle pilote le Cargo installé sur votre ordinateur. L’interface est disponible en anglais et en français. Les onglets reprennent les actions du projet, ses dépendances, les outils installés et les versions de Rust.

![L’onglet Projet de Cargo UI](screenshots/main.png)

## Premier projet, à la souris

1. Lancez le binaire **cargo-ui** (ou **cargo-ui.exe** sous Windows). Rust et Cargo doivent être installés.
2. Cliquez sur **Nouveau projet**, choisissez le dossier parent avec **Parcourir**, puis saisissez le nom du projet. Cliquez sur **Exécuter**.
3. Cliquez sur **Ouvrir le projet créé**, puis sur **Lancer**. Le journal affiche le premier message de votre programme. **Retour** ramène à sa configuration.

**Ouvrir un projet** accepte le fichier `Cargo.toml` d’un projet existant. **Compiler** produit le programme, **Vérifier** recherche les erreurs et **Tester** lance ses tests. Le panneau **Configuration** permet de choisir le programme, le profil et les fonctionnalités.

## Les commandes de votre Cargo

L’onglet **Commandes** lit `cargo --list` dans le dossier choisi. Recherchez l’action en français ou par son nom Cargo, puis renseignez ses champs. **Afficher toutes les options de Cargo** présente les options annoncées par l’aide de la commande. Par exemple, **Générer la documentation** propose d’ouvrir les pages générées dans le navigateur. **Publier un paquet** propose une simulation par défaut.

Le catalogue inclut les alias et les extensions détectées. Les réglages, sous-commandes et restrictions de version proviennent du Cargo actif. Dans le mode avancé, chaque ligne correspond à un argument littéral. Le journal affiche les sorties et les erreurs et accepte des réponses du clavier. Le bouton **Terminal interactif**, dans les options avancées, lance aussi les extensions plein écran dans le terminal du système avec les paramètres choisis. Les outils externes peuvent présenter leur propre aide en anglais.

| Dépendances du projet | Commandes disponibles |
| --- | --- |
| ![Arbre des dépendances](screenshots/deptree.png) | ![Catalogue des commandes](screenshots/commands.png) |

**Outils** recherche les paquets sur crates.io, installe leurs exécutables et gère les mises à jour. **Versions Rust** affiche les chaînes d’outils connues de rustup et la version active dans le dossier de lancement.

![Outils installés avec Cargo](screenshots/cargo_install.png)

## Construire cette version

Depuis la racine du dépôt, avec une installation rustup et une chaîne de compilation C/C++ fonctionnelle :

```sh
rustup update stable
cargo +stable build --release --locked
```

Ouvrez ensuite `target/release/cargo-ui` (ou `target/release/cargo-ui.exe`). Pour un lancement en développement ou une installation comme sous-commande Cargo :

```sh
cargo +stable run --locked
cargo +stable run --locked -- ../mon-projet
cargo +stable install --locked --path .
cargo ui --manifest-path ../mon-projet/Cargo.toml
```

Sous Linux, l’application prend en charge Wayland et X11. Le sélecteur de fichiers utilise le portail du bureau. Sous Debian ou Ubuntu, les dépendances de compilation s’installent avec :

```sh
sudo apt install build-essential cmake pkg-config libfontconfig1-dev libwayland-dev libxkbcommon-dev
```

Sous Windows, utilisez la chaîne Rust MSVC et les outils de compilation Visual Studio C++. Sous macOS, installez les outils en ligne de commande de Xcode.

## Créer un paquet installable

Depuis un clone Git du dépôt, avec Python 3.11 ou plus récent et les outils du tableau, lancez :

```sh
cargo install cargo-about --version 0.9.3 --locked --features cli
cargo dist
```

`cargo dist` compile la version release et dépose le paquet dans `dist/`. Le paquet contient le binaire, les icônes générées depuis le SVG, les métadonnées et les licences. Vous pouvez choisir le format avec `cargo dist --format <format>` et le dossier avec `--out-dir`.

| Système de compilation | Format | Outils de paquetage |
| --- | --- | --- |
| Debian et Ubuntu | `deb` · `.deb` | `dpkg-dev` et `dpkg` |
| Fedora | `rpm` · `.rpm` | `rpm-build` |
| Arch et Manjaro | `arch` · `.pkg.tar.zst` | `base-devel`, sous un compte utilisateur |
| macOS Intel et Apple Silicon | `dmg` · `.app` dans un `.dmg` | Outils Apple `iconutil`, `codesign` et `hdiutil` |
| Windows x64 | `nsis` · installateur `.exe` | NSIS, SDK Windows et outils Visual Studio C++ |
| FreeBSD | `freebsd` · `.pkg` | `pkg`, `cmake`, `pkgconf` et bibliothèques graphiques |

Le workflow **Build Cargo UI packages** génère tous ces formats à la demande, à la création d’un tag `v*` ou lorsqu’une pull request touche les fichiers concernés. Il compile sur chaque système cible et fournit les paquets comme artefacts GitHub Actions. L’installateur Windows n’a pas de signature Authenticode. L’application macOS a une signature locale et n’est pas notariée.

Pour utiliser Cargo UI après l’installation, installez aussi Rust et Cargo, par exemple avec rustup.

## Vérifications

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

## Licences

Le code source de Cargo UI est disponible sous [licence MIT](LICENSE-MIT) ou [Apache 2.0](LICENSE-APACHE). L’application complète est distribuée sous [GPLv3](LICENSE-GPL). Les polices [Inter](ui/fonts/OFL.txt) et [IBM Plex Mono](ui/fonts/IBMPlexMono-OFL.txt) utilisent la SIL Open Font License.
