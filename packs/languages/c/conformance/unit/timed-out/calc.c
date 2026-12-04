int add(int a, int b) { return a + b; }

int twice(int a) {
    volatile int spin = 1;
    while (spin) {}
    return 2 * a;
}
