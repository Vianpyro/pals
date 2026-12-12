Dire de chaque nombre s'il est premier. Les nombres vont jusqu'à $2^{62}$ : la division par tous les entiers jusqu'à $\sqrt{n}$ est bien trop lente.

Le test de Miller-Rabin tire une base $a$ au hasard. Si $n$ est premier, il l'accepte toujours ; s'il est composé, il le rejette avec une probabilité d'au moins $3/4$. Avec $k$ bases tirées indépendamment, l'erreur tombe sous $4^{-k}$. Le test de Fermat seul ne suffit pas : les nombres de Carmichael le trompent pour toute base première avec eux.

**Entrée :** une première ligne contenant le nombre $q$ de nombres, $1 \le q \le 500$, puis $q$ lignes contenant chacune un entier $n$, avec $2 \le n < 2^{62}$.

**Sortie :** pour chaque nombre, dans l'ordre, une ligne contenant `premier` ou `composé`.
