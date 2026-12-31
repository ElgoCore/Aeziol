# Suivi des tickets

Utiliser exclusivement [GitHub Issues](https://github.com/ElgoCore/Aeziol/issues). Les PR externes ne constituent pas une file de demandes. Appliquer les vérifications de [AGENTS](../../AGENTS.md) et les [états](triage-labels.md).

```powershell
gh issue list -R ElgoCore/Aeziol --state all
gh issue view NUMERO -R ElgoCore/Aeziol --comments
gh issue create -R ElgoCore/Aeziol --title TITRE --body-file FICHIER
gh issue edit NUMERO -R ElgoCore/Aeziol --add-label ETAT --remove-label ANCIEN
gh issue comment NUMERO -R ElgoCore/Aeziol --body-file FICHIER
```

Distinguer parent de suivi et travail exécutable. Relier les dépendances par numéros réels. Vérifier les relations sur GitHub après chaque résolution. Une intégration dans le parent ne débloque que les branches de la même pile qui contiennent le changement. Ailleurs attendre la livraison sur main. Si la clôture automatique manque après fusion racine, utiliser `gh issue close NUMERO -R ElgoCore/Aeziol --comment LIEN_PR` uniquement pour un ticket entièrement livré. Garder #15 référencé par la PR Rust.
