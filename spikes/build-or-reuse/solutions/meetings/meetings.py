import sys
data = sys.stdin.read().split()
iv = sorted(zip(map(int, data[1::2]), map(int, data[2::2])), key=lambda x: x[1])
count, end = 0, -1
for d, f in iv:
    if d >= end:
        count, end = count + 1, f
print(count)
