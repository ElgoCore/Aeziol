<!--

Conserver les rubriques « Périmètre », « Implémentation » et « Comment tester ». Garder les autres uniquement si elles sont pertinentes.

Rédiger la description dans le style de l’utilisateur pour le public visé, en français direct, concis et naturel.
Si des PR ou des messages professionnels rédigés par l’utilisateur pour ce public sont disponibles et autorisés, s’inspirer de leur ton et de leur vocabulaire.
Corriger les coquilles, garder un ton professionnel et éviter le jargon inutile. Réserver les emojis au guide des projets personnels.
Préserver les faits, les preuves et les incertitudes pour que l’IA chargée de la revue puisse vérifier chaque affirmation.

-->

## Périmètre

<!-- Lister les tickets impactés par la PR.
Utiliser Closes pour les tickets résolus par la fusion vers la branche principale.
Utiliser Refs pour les tickets seulement référencés ou intégrés dans une PR parent. -->

- Closes #<ticket réellement résolu>
- Refs #<ticket lié>

## Implémentation

<!-- Décrire les modifications réalisées et leur fonctionnement.
Préciser les décisions techniques, les compromis et les éventuels impacts.
Signaler les fichiers ou comportements nécessitant une attention particulière lors de la revue. -->

## Captures d'écran / GIF

<!-- Pour tout changement visuel ou interactif, joindre des captures ou une vidéo au format GIF.
Joindre des preuves issues de l'application réelle ; ne jamais inventer un avant/après.
Supprimer la section si aucun changement visuel n'est concerné. -->

| Avant | Après |
| ----- | ----- |
|       |       |

## Comment tester

<!-- Donner une procédure reproductible permettant de vérifier chaque comportement modifié.
Préciser les prérequis, les étapes, le résultat attendu et le résultat réellement observé.
Joindre les résultats des tests exécutés et signaler explicitement ceux qui n'ont pas pu être effectués.
Ne jamais présenter un résultat supposé comme validé. -->

<!-- La revue IA indépendante doit porter sur la tête et la base exactes. Consigner son verdict dans une review GitHub distincte. Toute modification impose une nouvelle revue intégrale avant la fusion ; zéro défaut restant est requis. Ne jamais simuler une validation dans la description de la PR. -->

## Guide des emojis

<!-- Section réservée aux projets personnels.
Ne pas inclure cette section dans une PR professionnelle. -->

**Pour les IA chargées de la revue :** utiliser les emojis pour qualifier les remarques, en citant les éléments de preuve et les fichiers ou lignes concernés. Complimenter les points réellement réussis ; demander l'arbitrage de l'utilisateur si une décision humaine ou un manque d'information empêche de conclure. Une question empêchant de vérifier le résultat est bloquante.

| Type | Emojis | Signification |
| ---- | ------ | ------------- |
| Bloquant | 🔴 ❌ 🚨 | Problème à corriger avant la fusion |
| Non bloquant | 🟡 💡 🤔 💭 | Suggestion ou question n'empêchant pas la fusion |
| Compliment | 🟢 💚 😍 👍 🙌 | Point positif |

<!-- Aeziol — Préciser la branche cible, la version, les relations entre PR et les risques de routage, restauration ou OAuth. Vérifier les langues concernées et la direction artistique. Isoler les essais audio. Exclure secrets, journaux bruts, identifiants et chemins personnels. -->
