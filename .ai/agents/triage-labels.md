# Libellés de triage

| État de triage | Libellé GitHub | Signification |
| --- | --- | --- |
| `needs-triage` | `needs-triage` | Le ticket doit être évalué. |
| `needs-info` | `needs-info` | Des précisions sont nécessaires pour avancer. |
| `ready-for-agent` | `ready-for-agent` | Un agent peut réaliser le travail en autonomie. |
| `ready-for-human` | `ready-for-human` | Le travail doit être réalisé par une personne. |
| `wontfix` | `wontfix` | Le ticket est clos sans mise en œuvre. |
| En attente du GO | `waiting-for-go` | Plan approuvé, développement en attente du GO. |
| Bloqué | `blocked` | Dépendance non satisfaite. |
| En cours | `in-progress` | Travail réservé. |
| Intégré | `integrated` | Intégré dans un parent, encore ouvert avant livraison sur main. |

Après GO explicite, retirer waiting-for-go des seuls travaux exécutables autorisés. Appliquer ready-for-agent si le travail est spécifié, testable et débloqué, sinon blocked si une dépendance manque. Aucun parent de suivi ne devient ready-for-agent. Retirer ready-for-agent à la réservation. Réévaluer les dépendances à chaque résolution.
