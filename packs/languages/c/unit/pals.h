// What the judge generates for each test file, and the runner's main runs (ADR-0045)
#ifndef PALS_H
#define PALS_H

#include <stddef.h>

struct pals_test {
    const char *name;
    void (*run)(void);
};

extern const struct pals_test pals_tests[];
extern const size_t pals_count;

#endif
