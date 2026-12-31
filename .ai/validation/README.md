# Contrôles reproductibles

## Documentation seule

Depuis la racine, comparer la tête à la base Rust exacte avec `git diff --check BASE...HEAD` et `git diff --name-status BASE...HEAD`. Vérifier les liens relatifs, le modèle unique, les neuf états via `gh label list -R ElgoCore/Aeziol` et les exclusions via `git check-ignore -v .ai/local/probe .ai/work/probe target/probe`. Aucun artefact privé ni changement produit ou de version dans #15.

## Parcours produit à vérifier lors d’une intervention autorisée

Windows 11 x64 isolé, Rust 1.97 ou supérieur, MSVC et SDK Windows, Discord Desktop suivant la sortie par défaut, deux sorties de test. Vérifier les tests simulés avant `cargo test --locked`. Pour le parcours réel, relever les sorties des trois rôles et lancer `cargo run --release --locked`.

1. Autoriser Discord, choisir la seconde sortie et armer la règle. Vérifier qu’aucun rôle ne bascule avant confirmation du vocal, puis contrôler les trois sorties.
2. Quitter et revenir en moins de deux secondes. Vérifier l’absence de restauration transitoire. Quitter durablement et mesurer le délai de restauration attendu de deux secondes.
3. Refaire le parcours avec changement manuel, puis perte IPC. Vérifier respectivement la priorité manuelle et l’absence de restauration sur simple déconnexion IPC.
4. Sur une session de test interrompue, vérifier la récupération proposée et le traitement d’une sortie absente. Arrêter en cas de route ambiguë. Vérifier et rétablir les sorties initiales sur le banc avant de terminer.

Consigner révision, environnement, états attendus et observés, durées en ms, CPU en % et mémoire en Mio au repos et en vocal, fenêtre visible puis masquée. Aucun seuil de consommation validé. Joindre uniquement des preuves expurgées. Aucun de ces essais produit n’est attesté par la migration.
