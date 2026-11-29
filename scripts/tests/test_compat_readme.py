import runpy
import unittest
from pathlib import Path

SCRIPT = runpy.run_path(str(Path(__file__).resolve().parents[1] / "compat-readme.py"))


class CompatReadme(unittest.TestCase):
    def test_the_readme_matches_the_registry(self):
        SCRIPT["main"](["--check"])

    def test_windows_and_renpy_games_are_never_named(self):
        games = [
            {"system": "renpy", "key": "SecretName", "status": "boots"},
            {"system": "windows", "key": "OtherName", "status": "boots"},
            {"system": "ps5", "key": "PPSA00000", "title": "A | B", "status": "gameplay"},
        ]
        text = SCRIPT["render"](games)
        self.assertNotIn("SecretName", text)
        self.assertNotIn("OtherName", text)
        self.assertIn("| PlayStation 5 | A \\| B | Playable |", text)
        self.assertIn("| Ren'Py | 0 | 0 | 1 |", text)


if __name__ == "__main__":
    unittest.main()
