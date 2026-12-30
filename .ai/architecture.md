# Architecture de la réécriture

Le [manifeste](../Cargo.toml) fixe Rust et GPUI sous Windows. [Le Passage](../src/passage.rs) présente l’état et les commandes. [Discord](../src/discord.rs) utilise le canal IPC local avec [autorisation](../src/discord_auth.rs) et [suivi vocal](../src/discord_voice.rs).

[L’automatisation](../src/automation.rs) relie les événements aux décisions de [routage](../src/routing.rs). L’accès aux [sorties Windows](../src/windows_route.rs) a un effet global. Conserver l’instantané avant toute écriture et vérifier la propriété de la route avant restauration. Une perte IPC ne prouve pas une sortie de vocal. Voir les [contraintes de reprise](../ROLE.md).
