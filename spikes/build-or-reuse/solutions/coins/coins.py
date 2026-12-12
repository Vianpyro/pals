k, s = map(int, input().split())
cs = list(map(int, input().split()))
INF = s + 1
best = [0] + [INF] * s
for c in cs:
    for v in range(c, s + 1):
        if best[v - c] + 1 < best[v]:
            best[v] = best[v - c] + 1
print(best[s] if best[s] <= s else -1)
