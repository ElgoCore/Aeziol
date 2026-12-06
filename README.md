# Aeziol

Aeziol est un utilitaire Windows qui fait le lien entre le vocal de Discord et la sortie audio de Windows. Le premier incrément Rust/GPUI permet de lire la sortie multimédia actuelle et de choisir une destination parmi les sorties de lecture actives. La sélection dure le temps de la session. Le routage et la connexion à Discord restent à développer.

## Lancer le Passage

Sous Windows 11 x64, utiliser Rust 1.97 ou plus récent et les outils de compilation MSVC avec le SDK Windows.

```powershell
cargo run --release --locked
```

Le Passage charge les sorties au démarrage puis à la demande via « Actualiser ». La lecture de Core Audio s’exécute en arrière-plan. GPUI Fast planifie le rendu Windows à la demande.

## Documentation

- [Rôle du projet](ROLE.md) · Ce qu’Aeziol automatise et comment il rend la main.
- [Interface](docs/INTERFACE.md) · Le Passage, les réglages et l’identité visuelle.
- [Animations](docs/ANIMATIONS.md) · Les états à rendre perceptibles et le comportement de la fenêtre en arrière-plan.
