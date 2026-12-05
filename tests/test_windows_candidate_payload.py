"""Focused tests of fail-closed NSIS payload identity checks."""
import importlib.util
from pathlib import Path
import unittest

path = Path(__file__).resolve().parents[1] / "tools/verify-windows-candidate-payload.py"
spec = importlib.util.spec_from_file_location("payload_verifier", path)
v = importlib.util.module_from_spec(spec)
spec.loader.exec_module(v)


class PayloadContract(unittest.TestCase):
    def listing(self, members):
        return "Type = Nsis\n----------\n" + "\n".join("Path = " + x for x in members)

    def test_known_archive(self):
        self.assertEqual(set(v.archive_members(self.listing(v.EXPECTED))), v.EXPECTED)

    def test_duplicate_and_extra_rejected(self):
        for members in (list(v.EXPECTED) + [v.DCH], list(v.EXPECTED) + ["other.exe"]):
            with self.assertRaises(ValueError):
                v.archive_members(self.listing(members))

    def test_escape_rejected(self):
        for name in ("../node.exe", "C:/node.exe", "node.exe:stream", "/node.exe"):
            with self.assertRaises(ValueError):
                v.archive_members(self.listing([name]))

    def test_exact_marker_transform(self):
        self.assertEqual(v.desktop_transform(b"a" + v.UNK + b"b" + v.NSS,
                                             b"a" + v.NSS + b"b" + v.NSS)["changedBytes"], 3)

    def test_already_marked(self):
        self.assertEqual(v.desktop_transform(v.NSS, v.NSS)["changedBytes"], 0)

    def test_other_difference_rejected(self):
        for a, b in ((v.UNK + b"x", v.NSS + b"y"), (v.UNK * 2, v.NSS + v.UNK),
                     (v.UNK, v.UNK), (b"x", b"x"), (v.UNK, v.NSS + b"x")):
            with self.assertRaises(ValueError):
                v.desktop_transform(a, b)


if __name__ == "__main__":
    unittest.main()
