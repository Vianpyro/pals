import sys

data = list(map(int, sys.stdin.read().split()))
meetings = sorted(zip(data[1::2], data[2::2]), key=lambda meeting: meeting[1])
count, free_at = 0, 0
for start, end in meetings:
    if start >= free_at:
        count, free_at = count + 1, end
print(count)
