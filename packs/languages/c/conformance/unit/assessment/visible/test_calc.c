#include "unity.h"

int add(int a, int b);
int twice(int a);

void setUp(void) {}
void tearDown(void) {}

void test_add(void) { TEST_ASSERT_EQUAL_INT(5, add(2, 3)); }

static void test_twice(void) { TEST_ASSERT_EQUAL_INT(8, twice(4)); }

void test_zero(void) { TEST_ASSERT_EQUAL_INT(0, add(0, 0)); }
