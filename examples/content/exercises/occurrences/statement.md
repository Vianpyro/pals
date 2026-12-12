Compter les positions du texte où commence le motif. Les occurrences peuvent se chevaucher : `aa` apparaît trois fois dans `aaaa`.

Comparer le motif à chaque position coûte jusqu'à $|T| \times |P|$ comparaisons. L'algorithme de Knuth-Morris-Pratt n'en fait qu'au plus $2|T|$ après un prétraitement du motif en $O(|P|)$ ; celui de Rabin-Karp compare des empreintes calculées par fenêtre glissante.

**Entrée :** une première ligne contenant le texte $T$, puis une ligne contenant le motif $P$, tous deux formés de lettres minuscules sans accent, avec $1 \le |P| \le |T| \le 50\,000$.

**Sortie :** une ligne contenant le nombre d'occurrences de $P$ dans $T$.
