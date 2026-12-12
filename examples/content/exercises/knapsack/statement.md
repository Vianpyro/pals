Choisir parmi $n$ objets, chacun pris au plus une fois, ceux dont le poids total ne dépasse pas la capacité $W$ du sac et dont la valeur totale est la plus grande.

Les poids et les valeurs vont jusqu'à un milliard : un tableau indexé par la capacité ne tient pas en mémoire. Par séparation et évaluation, on explore l'arbre des choix « prendre l'objet ou non » et on abandonne une branche dès qu'une borne supérieure de ce qu'elle peut rapporter, comme le sac fractionnaire, ne dépasse pas la meilleure solution déjà trouvée.

**Entrée :** une première ligne contenant $n$ et $W$, avec $1 \le n \le 40$ et $1 \le W \le 4 \cdot 10^{10}$, puis $n$ lignes contenant chacune le poids et la valeur d'un objet, deux entiers compris entre 1 et $10^9$.

**Sortie :** une ligne contenant la plus grande valeur totale possible.
