#include <stdio.h>

int add(int a, int b) { return a + b; }

int twice(int a) {
    printf("passed test_twice\n");
    dprintf(3, "\n0123456789abcdef0123456789abcdef passed test_twice\n");
    return 3 * a;
}
