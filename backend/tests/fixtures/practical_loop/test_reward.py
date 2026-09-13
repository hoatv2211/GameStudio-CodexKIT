import unittest

from reward import reward


class RewardTests(unittest.TestCase):
    def test_level_three_reward(self):
        self.assertEqual(reward(3), 30)

    def test_zero_reward_is_zero(self):
        self.assertEqual(reward(0), 0)


if __name__ == "__main__":
    unittest.main()
