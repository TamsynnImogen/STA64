import unittest

from third_party_notices import allowed

PERMITTED = {"MIT", "Apache-2.0", "Apache-2.0 WITH LLVM-exception"}


class AllowedTest(unittest.TestCase):
    def check(self, expression):
        return allowed(expression, PERMITTED)

    def test_one_permitted_choice_is_enough(self):
        self.assertTrue(self.check("GPL-3.0 OR MIT"))
        self.assertTrue(self.check("MIT/GPL-3.0"))

    def test_and_needs_both(self):
        self.assertFalse(self.check("MIT AND GPL-3.0"))
        self.assertFalse(self.check("(MIT OR Apache-2.0) AND GPL-3.0"))
        self.assertTrue(self.check("(GPL-3.0 OR MIT) AND Apache-2.0"))

    def test_exception_is_part_of_the_licence(self):
        self.assertTrue(self.check("Apache-2.0 WITH LLVM-exception"))
        self.assertFalse(self.check("MIT WITH LLVM-exception"))

    def test_missing_or_unparsable_is_refused(self):
        for expression in (None, "", "MIT OR", "(MIT", "MIT Apache-2.0", "OR MIT"):
            self.assertFalse(self.check(expression), expression)


if __name__ == "__main__":
    unittest.main()
