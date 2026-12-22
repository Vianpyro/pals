import sys
from array import array
from bisect import bisect_right


def subsets(items):
    weights, values = array("q", [0]), array("q", [0])
    for weight, value in items:
        weights.extend([w + weight for w in weights])
        values.extend([v + value for v in values])
    return weights, values


data = sys.stdin.read().split()
n, capacity = int(data[0]), int(data[1])
items = [(int(data[2 + 2 * i]), int(data[3 + 2 * i])) for i in range(n)]

# Keep only the right subsets no lighter subset beats, so each left subset needs one search
right_weights, right_values = subsets(items[n // 2 :])
front_weights, front_values = array("q"), array("q")
for i in sorted(range(len(right_weights)), key=right_weights.__getitem__):
    weight, value = right_weights[i], right_values[i]
    if weight <= capacity and (not front_values or value > front_values[-1]):
        front_weights.append(weight)
        front_values.append(value)
del right_weights, right_values

answer = 0
for weight, value in zip(*subsets(items[: n // 2])):
    if weight <= capacity:
        best = front_values[bisect_right(front_weights, capacity - weight) - 1]
        answer = max(answer, value + best)
print(answer)
