# Aeziol

<img src="assets/aeziol-cicada.svg" width="72" alt="La cigale d’Aeziol">

Aeziol suit le vocal de Discord Desktop et bascule les sorties par défaut de Windows vers la destination choisie. À la sortie du vocal, il remet les rôles Console, Multimédia et Communications sur leurs sorties précédentes.

## Lancer le Passage

Sous Windows 11 x64, utiliser Rust 1.97 ou plus récent et les outils de compilation MSVC avec le SDK Windows.

```powershell
cargo run --release --locked
```

1. Lancez Discord Desktop, puis cliquez sur « Autoriser Discord » dans Aeziol et acceptez la demande dans Discord.
2. Choisissez une sortie de lecture et cliquez sur « Activer l’automatisation ».
3. Rejoignez un vocal. Le Passage affiche la sortie basculée dès que Discord confirme la connexion vocale. En quittant le vocal, Aeziol attend deux secondes pour laisser passer les changements rapides de salon, puis restaure les sorties.
4. « Arrêter » désarme la règle. « Restaurer maintenant » rend les sorties précédentes disponibles immédiatement quand Aeziol possède encore la route. Si vous avez choisi une autre sortie dans Windows, votre choix prime. Après une interruption, le Passage peut proposer la restauration du journal local.

La destination et l’armement durent le temps de la session Aeziol. Discord doit être configuré pour suivre la sortie par défaut si vous souhaitez que son audio change avec la sortie système.

## Intégration Windows et Discord

Aeziol suit les événements du premier canal IPC Discord Desktop disponible et reconnu parmi les installations standard de l’utilisateur. Le client public d’Aeziol utilise OAuth PKCE, avec les accès `rpc` et `rpc.voice.read`. L’autorisation OAuth dépend des permissions accordées à cette application Discord. Le Gestionnaire d’identifiants Windows protège les jetons sur le poste. « Oublier l’autorisation » supprime le grant local. Les identifiants de salons ne sont pas conservés.

Le worker attend les événements du pipe local une fois connecté. Une reconnexion attend entre 2 et 30 secondes si Discord devient indisponible. Une perte de connexion au pipe garde la route jusqu’à une sortie confirmée ou une restauration demandée dans le Passage. Le journal de routage est sauvegardé avant d’écrire les sorties Windows et permet de récupérer un basculement interrompu. Aeziol vérifie chaque rôle avant de le restaurer et conserve un journal pour les sorties encore indisponibles. Le setter des sorties globales `IPolicyConfig` doit être vérifié sur les versions Windows ciblées.

- [Rôle du projet](ROLE.md)
- [Périmètre V1](docs/V1.md)
- [Interface](docs/INTERFACE.md)
- [Animations](docs/ANIMATIONS.md)
