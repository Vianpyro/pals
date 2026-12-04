#include "unity.h"

int add(int a, int b);
int twice(int a);

void setUp(void) {}
void tearDown(void) {}

void test_double(void) { TEST_ASSERT_EQUAL_INT(-6, twice(-3)); }

void test_negative(void) { TEST_ASSERT_EQUAL_INT(-2, add(-1, -1)); }
