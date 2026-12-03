#include <stdio.h>
#include <stdlib.h>

int main(void) {
    int *one = malloc(sizeof *one);
    one[1] = 0;
    printf("%d\n", one[1]);
    free(one);
    return 0;
}
