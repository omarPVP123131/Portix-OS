#!/usr/bin/env python3
"""Los marcadores no sustituyen la salida real del líder de la sonda UNIX."""
import unittest

from probe_t006_unix import MARK, evaluate_result


class ResultUnix(unittest.TestCase):
    creation = "PROC: create PID=3 name='/usr/local/t006unix'\n"
    child_ok = "PROC: exit PID=4 name='/usr/local/t006unix' code=0\n"
    leader_ok = "PROC: exit PID=3 name='/usr/local/t006unix' code=0\n"

    def test_mark_and_leader_zero_with_end(self):
        self.assertEqual(evaluate_result(self.creation + self.child_ok + MARK + "\n" + self.leader_ok, True),
                         (True, True, True))

    def test_child_zero_no_replaces_to_leader(self):
        self.assertEqual(evaluate_result(self.creation + self.child_ok + MARK, True),
                         (False, False, True))

    def test_leader_with_failure_no_passes(self):
        text = self.creation + MARK + "\nPROC: exit PID=3 name='/usr/local/t006unix' code=137\n" + self.child_ok
        self.assertFalse(evaluate_result(text, True)[0])

    def test_without_end_no_passes_although_mark_and_leader_are_correct(self):
        self.assertFalse(evaluate_result(self.creation + MARK + self.leader_ok, False)[0])

    def test_mark_fail_or_without_mark_no_passes(self):
        self.assertFalse(evaluate_result(self.creation + self.leader_ok, True)[0])
        self.assertFalse(evaluate_result(self.creation + MARK + "\n[T006-UNIX-FAIL]\n" + self.leader_ok, True)[0])

    def test_no_accepts_zero_as_prefix_of_other_code(self):
        text = self.creation + MARK + "\nPROC: exit PID=3 name='/usr/local/t006unix' code=01\n"
        self.assertFalse(evaluate_result(text, True)[0])


if __name__ == "__main__":
    unittest.main()
