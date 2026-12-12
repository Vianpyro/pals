t = input(); p = input()
fail, k = [0] * len(p), 0
for i in range(1, len(p)):
    while k and p[i] != p[k]:
        k = fail[k - 1]
    if p[i] == p[k]:
        k += 1
    fail[i] = k
count = k = 0
for c in t:
    while k and c != p[k]:
        k = fail[k - 1]
    if c == p[k]:
        k += 1
    if k == len(p):
        count += 1
        k = fail[k - 1]
print(count)
