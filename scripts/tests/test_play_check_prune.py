import importlib.util
import os
import tempfile
import unittest
from pathlib import Path

SPEC = importlib.util.spec_from_file_location(
    "play_check_prune", Path(__file__).parents[1] / "play_check_prune.py")
prune = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(prune)


class PruneTest(unittest.TestCase):
    def test_keeps_cited_recent_and_unrestored_runs(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            (root / "docs").mkdir()
            (root / "catalog").mkdir()
            (root / "docs/a.md").write_text("see data/play-checks/cited. ")
            files = ["cited/shot.png", "cited/sound.wav", "old/shot.png",
                     "unrestored/before/save", "new/shot.png", "loose.log"]
            checks = root / "data/play-checks"
            for name in files:
                (checks / name).parent.mkdir(parents=True, exist_ok=True)
                (checks / name).write_text("x")
            for path in sorted(checks.rglob("*"), reverse=True):
                if "new" not in path.parts:
                    os.utime(path, (0, 0))
            prune.prune(root, 7)
            left = sorted(str(p.relative_to(checks)) for p in checks.rglob("*") if p.is_file())
            self.assertEqual(left, ["cited/shot.png", "new/shot.png", "unrestored/before/save"])


if __name__ == "__main__":
    unittest.main()
