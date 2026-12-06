# Rôle d’Aeziol

Aeziol est un passage audio local entre Discord Desktop et Windows. Quand l’utilisateur rejoint un vocal, Aeziol peut diriger la sortie audio globale de Windows vers l’appareil qu’il a choisi. Quand le vocal se termine, il rend le son aux sorties qu’il avait trouvées. Une personne qui passe de ses enceintes à son casque pour parler devrait pouvoir activer la règle une fois, comprendre ce qui se passe et reprendre la main immédiatement.

## Parcours principal

1. L’utilisateur autorise Aeziol auprès de Discord, choisit une destination et active l’automatisation. Une destination absente ou déjà utilisée doit donner un état compréhensible.
2. Une connexion vocale confirmée déclenche la règle. Aeziol relève les sorties Windows des rôles Console, Multimédia et Communications avant de les modifier. Il consigne cet instantané sur disque avant de basculer et confirme le résultat après l’opération.
3. Les changements rapides de salon et les reconnexions peuvent faire partie de la même présence. La sortie complète de toutes les présences suivies déclenche un délai de stabilisation réglable. Un retour en vocal pendant ce délai annule la restauration imminente.
4. Si la route appartient toujours à Aeziol, il restaure chacune des sorties précédentes. L’utilisateur peut demander cette restauration depuis le Passage pendant qu’elle est encore possible.
5. Le choix manuel d’une sortie est prioritaire. Aeziol lui rend la main et évite une restauration tardive qui annulerait ce choix.

## Quand la route est incertaine

- Une sortie exclue du déclenchement reste sous le contrôle de l’utilisateur. Les réglages expliquent cet effet au niveau de la règle Discord.
- En cas d’échec en cours de basculement, Aeziol tente de revenir aux sorties de départ. Le journal de routage reste disponible tant que l’échec ou la restauration demande une intervention.
- Après un arrêt brutal, Aeziol vérifie que la route actuelle correspond encore à celle qu’il avait appliquée et que les sorties précédentes existent. Une récupération peut alors être proposée. Une route devenue ambiguë doit donner un état explicite et laisser la main à l’utilisateur.
- Masquer la fenêtre conserve l’automatisation via la zone de notification. Quitter réellement ferme l’application et traite la restauration qui lui incombe avant de rendre la main.

## Périmètre et confiance

La règle porte sur les sorties par défaut de Windows pour l’ensemble du système. Le rôle d’Aeziol se limite à l’état vocal de Discord Desktop et au choix de sortie, avec autorisation explicite. L’intégration historique utilisait Discord RPC local et OAuth avec PKCE. L’intégration Rust devra vérifier les interfaces prises en charge au moment de sa conception. La lecture de messages, la modification des réglages internes de Discord et le routage application par application sont hors périmètre.

Les préférences et l’état de restauration restent sur le poste. Les jetons doivent être protégés par le système et réservés aux échanges nécessaires à l’autorisation. Les diagnostics masquent les secrets et écartent les identifiants de serveurs et de salons. Les contrôles automatisés de routage doivent pouvoir tourner avec des sorties simulées, puis la séquence réelle sera vérifiée sur Windows avec des périphériques de test.

L’ordre de reprise reste à décider pour la première utilisation guidée, les thèmes secondaires, l’ambiance musicale, les mises à jour et la distribution. Le premier parcours utile est celui qui permet de choisir une sortie, de voir l’état de la règle et de retrouver la sortie précédente de manière sûre.
