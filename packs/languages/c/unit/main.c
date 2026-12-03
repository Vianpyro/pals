// The main of every unit-test program (ADR-0045): runs the tests named in its arguments in order,
// Writes one line per test, after the nonce read on its standard input
#include <stdio.h>
#include <string.h>
#include <unistd.h>

#include "pals.h"
#include "unity_internals.h"

static char said[4096];
static size_t used;

// Unity's output, kept instead of printed: a failure's message ends up on the test's line
void pals_output(int c) {
    if (used < sizeof said - 1) {
        said[used++] = c == '\n' || c == '\r' ? ' ' : (char)c;
    }
}

static const struct pals_test *find(const char *name) {
    for (size_t i = 0; i < pals_count; i++) {
        if (strcmp(pals_tests[i].name, name) == 0) {
            return &pals_tests[i];
        }
    }
    return NULL;
}

// What follows Unity's ":FAIL: ", without the spaces that newlines became
static const char *message(void) {
    said[used] = '\0';
    while (used > 0 && said[used - 1] == ' ') {
        said[--used] = '\0';
    }
    const char *failure = strstr(said, ":FAIL: ");
    return failure ? failure + strlen(":FAIL: ") : "";
}

int main(int argc, char **argv) {
    char nonce[64];
    if (!fgets(nonce, sizeof nonce, stdin)) return 2;
    nonce[strcspn(nonce, "\n")] = '\0';

    // The lines go to a copy of the standard output; what the student's code prints, nowhere
    int copy = dup(STDOUT_FILENO);
    FILE *lines = copy < 0 ? NULL : fdopen(copy, "w");
    if (!lines || !freopen("/dev/null", "w", stdout)) {
        return 2;
    }

    UnityBegin("tests");
    for (int arg = 1; arg < argc; arg++) {
        const struct pals_test *test = find(argv[arg]);
        if (!test) return 2;

        UNITY_COUNTER_TYPE failures = Unity.TestFailures;
        UNITY_COUNTER_TYPE ignores = Unity.TestIgnores;
        used = 0;
        UnityDefaultTestRun(test->run, test->name, 0);

        // The publisher refuses TEST_IGNORE: one that gets through is not a pass
        if (Unity.TestIgnores > ignores) {
            fprintf(lines, "\n%s failed %s ignored\n", nonce, test->name);
        } else if (Unity.TestFailures > failures) {
            fprintf(lines, "\n%s failed %s %s\n", nonce, test->name, message());
        } else {
            fprintf(lines, "\n%s passed %s\n", nonce, test->name);
        }
        fflush(lines);
    }
    return 0;
}
