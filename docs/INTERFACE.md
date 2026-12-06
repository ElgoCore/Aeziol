# Interface

[Le rôle d’Aeziol](../ROLE.md) donne le comportement que l’interface doit rendre lisible. Le Passage est l’écran d’accueil et la surface à dessiner en premier. À l’ouverture, on doit voir en quelques secondes si Discord est prêt, si l’automatisation est active et où le son peut partir.

## Passage

| Zone | Information et action |
| --- | --- |
| Source Discord | État vocal textuel avec pictogramme. Distinguer Discord absent, prêt hors vocal, connexion ou reconnexion, vocal établi, autorisation requise et état indisponible. Présenter l’action d’autorisation quand elle est nécessaire. |
| Centre du Passage | Commande explicite pour activer ou arrêter l’automatisation. Le tracé relie visuellement la source à la destination. Le contrôle historique se repliait en une petite commande d’activation à l’arrêt et montrait la cigale avec une commande d’arrêt quand il était déployé. Garder l’idée de place rendue à la route, avec un libellé et un état accessibles dans les deux poses. |
| Destination | Choix de la sortie cible. Rendre visibles la destination manquante, indisponible ou déjà en cours d’utilisation. Un nom long doit rester consultable. |
| Sortie Windows | Au repos, montrer la sortie courante et permettre de la changer. Lorsqu’une restauration est due, afficher la sortie à retrouver et proposer « Restaurer maintenant ». La sortie courante et la destination choisie restent deux notions distinctes. |

Une application prête à agir, une sortie effectivement basculée et une restauration en attente doivent chacune se lire sans connaître le sens des couleurs ou du mouvement. Le tracé explique la disponibilité et l’état de la règle. La ligne de sortie indique ce que Windows utilise réellement.

## Navigation et réglages

- **Discord** réunit le Passage et ses réglages dans la même section. Une commande compacte et nommée ouvre les réglages Discord et permet de revenir au Passage. Deux cartes suffisaient à distinguer connexion/autorisation d’un côté et comportement de la règle de l’autre. Garder ce regroupement et laisser les cartes s’empiler lorsque l’espace manque.
- **Réglages Discord** présente l’état de connexion et les actions d’autorisation. Il rassemble le délai de restauration, les notifications liées au routage et les sorties exclues. Les réglages de détection avancée restent secondaires dans cette vue. La liste des exclusions doit absorber les noms longs et les nombreux périphériques.
- **Réglages généraux** regroupe les préférences d’interface et d’application. Le modèle existant montrait des résumés courts, avec un détail dédié pour la langue, le thème, le comportement, la musique et la maintenance. Chaque éditeur doit donner un chemin de retour prévisible.
- **Fenêtre et zone de notification** ouvrent le [menu de fermeture V1](V1.md#menu-de-fermeture) au clic sur la croix. Cacher laisse le Passage fonctionner et l’icône Windows permet de rouvrir l’interface. Les erreurs qui demandent un choix apparaissent près de l’action concernée ou dans un dialogue avec un focus identifiable.

Si la première utilisation guidée revient, conserver sa progression « essentiels, ambiance, thème ». L’autorisation et la destination ont priorité sur les choix d’apparence.

## Identité visuelle

L’identité vient d’Elgo. Surfaces presque noires, texte chaud, fines lignes colorées et cigale liée au passage donnent un point de départ. La palette Elgo historique associait un fond proche de `#070709`, un accent or `#F2D98A` et un or secondaire `#DEBD68`. Ce sont des repères. La palette secondaire servait au survol des boutons neutres, les actions de succès ou de danger gardant leur signification visuelle et textuelle. Prévoir des états distincts au clavier, au survol, à la pression et quand une commande est indisponible.

Elna, Ilyors, Cherry, Yuna, Lilith et Chaos étaient des variantes d’identité. Conserver cette direction comme réserve de design. Le rendu procédural de Chaos et les médias décoratifs restent à arbitrer. Conserver le [logo d’origine d’Aeziol](../assets/aeziol-cicada.svg). Les compositions, tailles, polices et espacements pourront évoluer librement en GPUI.

## Lecture sur Windows

Préserver la hiérarchie dans une fenêtre compacte et quand la mise à l’échelle de Windows augmente. Les zones de réglages plus denses peuvent défiler localement. Le Passage doit garder ses actions principales repérables. Vérifier la tabulation, la visibilité du focus, les noms accessibles et le retour du focus après un dialogue. Le français, l’anglais et l’arabe formaient le périmètre de localisation historique. Si l’arabe est repris, vérifier le sens de lecture et les libellés de source et de destination ensemble.

Repères historiques facultatifs · Navigation et commande centrale `a123c2a7`, fermeture `e2bddef0`, survol `408ab6ef`, réglages Discord `7bccd934`.
