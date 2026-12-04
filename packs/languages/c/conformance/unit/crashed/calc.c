#include <stddef.h>

int add(int a, int b) { return a + b; }

int twice(int a) {
    volatile int *nowhere = NULL;
    return *nowhere * a;
}
