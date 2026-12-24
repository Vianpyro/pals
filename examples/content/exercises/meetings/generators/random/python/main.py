import random
import sys

seed, n = map(int, sys.argv[1:])
random.seed(seed)
print(n)
for _ in range(n):
    start = random.randrange(10**9)
    print(start, min(start + random.randint(1, 10**6), 10**9))
