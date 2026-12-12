import sys
data = list(map(int, sys.stdin.read().split()))
n, cap = data[0], data[1]
items = sorted(zip(data[2::2], data[3::2]), key=lambda it: it[1] / it[0], reverse=True)
best = 0
def bound(i, w, v):
    for wi, vi in items[i:]:
        if wi <= w:
            w -= wi; v += vi
        else:
            return v + vi * w / wi
    return v
def explore(i, w, v):
    global best
    best = max(best, v)
    if i == n or bound(i, w, v) <= best:
        return
    wi, vi = items[i]
    if wi <= w:
        explore(i + 1, w - wi, v + vi)
    explore(i + 1, w, v)
explore(0, cap, 0)
print(best)
