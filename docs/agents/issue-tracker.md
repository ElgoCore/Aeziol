# Suivi des tickets

Utiliser GitHub Issues sur [ElgoCore/Aeziol](https://github.com/ElgoCore/Aeziol/issues). Passer `--repo ElgoCore/Aeziol` aux commandes `gh issue`.

- Lister les tickets ouverts avec `gh issue list --state open`.
- Lire un ticket et ses commentaires avec `gh issue view NUMÉRO --comments`.
- Créer un ticket avec `gh issue create --title TITRE --body-file FICHIER`.
- Ajouter ou retirer un libellé avec `gh issue edit NUMÉRO --add-label LIBELLÉ` ou `--remove-label LIBELLÉ`.
- Commenter avec `gh issue comment NUMÉRO --body-file FICHIER` et clôturer avec `gh issue close NUMÉRO`.

**PRs as a request surface: no.**
