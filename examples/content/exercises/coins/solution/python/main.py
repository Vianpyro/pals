import sys

k, total = map(int, sys.stdin.readline().split())
coins = list(map(int, sys.stdin.readline().split()))
unreachable = total + 1
fewest = [0] + [unreachable] * total
for amount in range(1, total + 1):
    for coin in coins:
        if coin <= amount and fewest[amount - coin] + 1 < fewest[amount]:
            fewest[amount] = fewest[amount - coin] + 1
print(fewest[total] if fewest[total] <= total else -1)
