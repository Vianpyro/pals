import sys


def front(items, capacity):
    # Subsets by increasing weight, each worth more than every lighter one
    weights, values = [0], [0]
    for weight, value in items:
        merged_weights, merged_values = [], []
        i = j = 0
        size = len(weights)
        while i < size or j < size:
            if j == size or (i < size and weights[i] <= weights[j] + weight):
                w, v = weights[i], values[i]
                i += 1
            else:
                w, v = weights[j] + weight, values[j] + value
                j += 1
            if w > capacity:
                break
            if not merged_values or v > merged_values[-1]:
                if merged_weights and merged_weights[-1] == w:
                    merged_values[-1] = v
                else:
                    merged_weights.append(w)
                    merged_values.append(v)
        weights, values = merged_weights, merged_values
    return weights, values


data = sys.stdin.read().split()
n, capacity = int(data[0]), int(data[1])
items = [(int(data[2 + 2 * i]), int(data[3 + 2 * i])) for i in range(n)]

left_weights, left_values = front(items[: n // 2], capacity)
right_weights, right_values = front(items[n // 2 :], capacity)

answer = 0
j = len(right_weights) - 1
for weight, value in zip(left_weights, left_values):
    while right_weights[j] > capacity - weight:
        j -= 1
    answer = max(answer, value + right_values[j])
print(answer)
