Rendre un montant $S$ avec le moins de pièces possible, chaque valeur de pièce étant disponible en quantité illimitée. Prendre la plus grosse pièce qui rentre ne donne pas toujours le meilleur rendu : avec des pièces de 1, 3 et 4, ce choix rend 6 en trois pièces ($4 + 1 + 1$) au lieu de deux ($3 + 3$).

La programmation dynamique calcule le meilleur rendu de chaque montant de 0 à $S$ à partir des montants plus petits.

**Entrée :** une première ligne contenant le nombre $k$ de valeurs de pièces et le montant $S$, avec $1 \le k \le 10$ et $0 \le S \le 50\,000$, puis une ligne contenant les $k$ valeurs, distinctes et comprises entre 1 et $10^4$.

**Sortie :** une ligne contenant le plus petit nombre de pièces dont la somme vaut $S$, ou `-1` si aucune combinaison ne la donne.
