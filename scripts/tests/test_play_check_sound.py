import array
import importlib.util
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parents[1] / "play_check_sound.py"
spec = importlib.util.spec_from_file_location("play_check_sound", SCRIPT)
sound = importlib.util.module_from_spec(spec)
spec.loader.exec_module(sound)


class SoundReport(unittest.TestCase):
    def test_silence_sound_and_clipping_are_told_apart(self):
        second = 100 * 2
        quiet = [0] * second
        tone = [8000, -8000] * (second // 2)
        clipped = [32767] * second
        data = array.array("h", quiet + tone + clipped).tobytes()
        report = sound.measure(data, rate=100)
        self.assertEqual(report["timeline"], ".##")
        self.assertEqual(report["seconds_with_sound"], 2)
        self.assertEqual(report["peak_dbfs"], 0.0)
        self.assertAlmostEqual(report["clipped_share"], 1 / 3, places=3)
        self.assertIsNone(sound.measure(array.array("h", quiet).tobytes(), rate=100)["rms_dbfs"])


if __name__ == "__main__":
    unittest.main()
