# Animations

Dans Aeziol, un mouvement doit aider à comprendre où en est le Passage ou confirmer une action. Le dessin et les durées sont libres dans GPUI. Le texte, l’état de la commande et la pose finale donnent la même information avec la préférence de mouvement réduit.

| Déclencheur | Intention à conserver | Fin, interruption et mouvement réduit |
| --- | --- | --- |
| Activation ou arrêt de l’automatisation | Déployer ou replier la commande centrale. La cigale apparaît à l’ouverture, le tracé s’étend et les contrôles gagnent en présence. À l’arrêt, revenir à la commande compacte. | Si l’utilisateur inverse son choix en cours de mouvement, partir de la pose visible et rejoindre le nouvel état. En mouvement réduit, rendre la pose correspondant à la décision immédiatement. |
| Changement d’état vocal | Fondre brièvement entre les pictogrammes. Une animation cyclique discrète indiquait connexion, changement de salon et reconnexion. Un pictogramme stable et le texte distinguent notamment l’absence, le vocal établi et l’indisponibilité. | Arrêter tout cycle à l’état stable, à la fermeture de la vue ou lorsque le mouvement réduit s’active. Un événement plus récent prime sur la transition en cours. |
| Autorisation perdue ou obtenue | Une rupture du tracé du côté Discord matérialise l’autorisation manquante. Une lueur brève confirmait la réussite dans les réglages. L’attente d’autorisation offre une action d’annulation. | Une rupture fixe et un libellé suffisent en mouvement réduit. Succès, annulation et échec affichent chacun leur résultat réel. L’indicateur d’attente disparaît dès que la tentative prend fin. |
| Survol ou focus d’une extrémité | Souligner doucement le segment concerné. Dans les réglages, un tracé vertical pouvait relier la liste des exclusions. | Garder seulement le segment pertinent à la sortie du survol ou après un déplacement du focus. À l’arrêt du mouvement, un contour fixe apporte le même retour. |
| Ouverture des réglages Discord, d’un éditeur ou d’un sélecteur | Un fondu du panneau entrant, un léger décalage d’un éditeur ou la rotation d’une flèche aident à suivre ce qui s’ouvre. Une pression courte donne un retour au bouton. | La navigation et le clavier restent utilisables. Rejoindre la pose finale et rendre le focus à la fermeture. En mouvement réduit, privilégier couleur, contour et état visible. |
| Notification fraîche | L’entrée courte d’une carte par fondu et léger déplacement attire l’œil sans bloquer le Passage. Les notifications rendent les résultats, erreurs et actions disponibles compréhensibles. | Le focus reste sur l’action en cours. Les informations nécessaires pour résoudre une erreur restent accessibles. Le mouvement réduit fait apparaître la carte directement. |

## Médias et visibilité

- Les couvertures de Musique et d’À propos peuvent reprendre le principe d’une image statique autonome, éventuellement relayée par une boucle muette. Garder l’image tant que la première image vidéo n’est pas prête et lorsque le mouvement est réduit ou que la lecture échoue. Une couverture cachée, minimisée ou fermée arrête de décoder et libère ses ressources.
- La musique d’ambiance est facultative et désactivée par défaut. Si elle revient, le volume, la lecture hors focus et la lecture fenêtre masquée sont des choix distincts. La lecture en arrière-plan fenêtre masquée dépendait de l’autorisation hors focus. Les couvertures et l’écoute ont des cycles indépendants.
- La fermeture d’une vue arrête ses animations, minuteurs et abonnements de rendu. Afficher de nouveau la fenêtre projette l’état métier courant. Le suivi vocal et la restauration restent actifs si la fenêtre a simplement été masquée.

## Vérifier sur la nouvelle interface

Sur Windows, lire le Passage à l’arrêt, pendant l’activation et après une perte d’autorisation. Enchaîner basculement inverse, changements rapides d’état vocal, navigation, masquage et passage au mouvement réduit en cours d’animation. Vérifier le texte, la pose finale, le focus et l’arrêt des boucles. Si les couvertures vidéo reviennent, observer la lecture à l’écran, la première image, le retour au statique et la fermeture. Les anciens essais hors écran ont aidé à vérifier les poses et le cycle des médias. La qualité de présentation réelle se vérifiera dans l’application GPUI.

Repères historiques facultatifs · Présence Discord `629af502`, commande centrale `a123c2a7`, préférence hors focus `a7a24e40`, comportement des couvertures étudié pendant la reconstruction Avalonia `73441b55`.
