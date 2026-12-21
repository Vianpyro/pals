import sys

text = sys.stdin.readline().strip()
pattern = sys.stdin.readline().strip()
count, start = 0, text.find(pattern)
while start != -1:
    count += 1
    start = text.find(pattern, start + 1)
print(count)
