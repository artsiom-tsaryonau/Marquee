#!/usr/bin/env python3
"""Boot check many games without looking at them.

    scripts/smoke-check.py [--seconds 45] [--out DIR] EDITION_ID...

Each game starts through `play-check.sh` (Marquee's own Play path on a hidden,
silent display). After --seconds this records whether the game was still running,
which windows it had and whether the screen was more than a flat colour. It sends
no input and prints no picture, so it says only that a game boots and draws, not
that it plays. Needs python-xlib and Pillow, like headless-drive.py.

Saves: play-check.sh protects emulator saves only. Windows and Ren'Py games write
to their prefix, ~/.renpy and their own folders; back those up first.
"""
import argparse
import json
import os
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def drive(session, *args):
    return subprocess.run(
        [sys.executable, str(ROOT / "scripts/headless-drive.py"), "--session", str(session), *args],
        capture_output=True, text=True, timeout=60, check=False,
    )


def screen(path):
    """(distinct colours, share of the most common one) on a small copy."""
    from PIL import Image

    image = Image.open(path).convert("RGB").resize((160, 90))
    colours = image.getcolors(160 * 90)
    return len(colours), max(count for count, _ in colours) / (160 * 90)


def check(edition, seconds, out):
    folder = out / edition
    folder.mkdir(parents=True, exist_ok=True)
    for name in ("exited", "xdisplay", "wayland", "stop", "screen.png"):
        (folder / name).unlink(missing_ok=True)
    result = {"edition": edition, "alive": False, "windows": [], "drawn": False}
    with open(folder / "check.log", "w") as log:
        run = subprocess.Popen(
            [str(ROOT / "scripts/play-check.sh"), edition, "--drive",
             "--seconds", str(seconds + 40), "--out", str(folder)],
            stdout=log, stderr=log,
        )
    try:
        deadline = time.time() + seconds
        while time.time() < deadline and run.poll() is None and not (folder / "exited").exists():
            time.sleep(1)
        result["alive"] = run.poll() is None and not (folder / "exited").exists()
        if result["alive"]:
            drive(folder, "seq", "shot screen")
            if (folder / "screen.png").is_file():
                colours, flat = screen(folder / "screen.png")
                result.update(colours=colours, flat=round(flat, 3))
                result["drawn"] = colours > 16 and flat < 0.98
            env = dict(os.environ, DISPLAY=(folder / "xdisplay").read_text().strip())
            listed = subprocess.run(
                [sys.executable, str(ROOT / "scripts/headless-drive.py"), "windows"],
                capture_output=True, text=True, env=env, timeout=30, check=False,
            )
            result["windows"] = [
                line.split(" ", 1)[1] for line in listed.stdout.splitlines()
                if line.endswith("mapped") and "steamcompmgr" not in line
            ]
        else:
            note = folder / "exited"
            result["exit"] = note.read_text().strip() if note.is_file() else "did not start"
    finally:
        (folder / "stop").touch()
        try:
            run.wait(timeout=90)
        except subprocess.TimeoutExpired:
            run.terminate()
            run.wait(timeout=30)
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("editions", nargs="+")
    parser.add_argument("--seconds", type=int, default=45)
    parser.add_argument("--out", type=Path, default=ROOT / "data/play-checks/smoke")
    args = parser.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    for edition in args.editions:
        result = check(edition, args.seconds, args.out.resolve())
        with open(args.out / "results.jsonl", "a") as results:
            results.write(json.dumps(result) + "\n")
        print(json.dumps(result), flush=True)


if __name__ == "__main__":
    main()
