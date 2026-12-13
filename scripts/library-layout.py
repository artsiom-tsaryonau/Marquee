#!/usr/bin/env python3
"""Preview of the one-folder-per-game layout. Reads the library; moves nothing.

    scripts/library-layout.py [--data DIR] [--root ~/Games/Marquee]

For every console game it prints what would move into
<root>/library/<system>/<Title [ID]>/game/. PSN and Vita installs move too, and
the emulator keeps a link to them. See docs/STORAGE_LAYOUT.md.
"""
import argparse
import collections
import re
import sqlite3
from pathlib import Path

KEPT_ELSEWHERE = {"renpy", "windows"}


def clean(title):
    title = re.sub(r"\((axekin\.com|Digital)\)|\[[^\]]*\]|\(Disc \d+\)", "", title)
    title = title.replace("™", "").replace("®", "")
    title = re.sub(r'[\\/:*?"<>|]', " ", title)
    return re.sub(r"\s+", " ", title).strip(" .")


def sources(system, path):
    """The files or folders that make up one game, and the emulator link needed."""
    parts = path.parts
    if system in ("ps4", "ps5"):
        folder = path.parent
        extras = [folder.with_name(folder.name + end) for end in ("-UPDATE", "-patch")]
        return [folder] + [e for e in extras if e.is_dir()], False
    if system == "ps3" and "dev_hdd0" in parts:
        return [Path(*parts[: parts.index("dev_hdd0") + 3])], True
    if system == "ps3" and "PS3_GAME" in parts:
        return [Path(*parts[: parts.index("PS3_GAME")])], False
    if system == "vita" and "app" in parts:
        return [Path(*parts[: parts.index("app") + 2])], True
    if system == "wiiu" and path.parent.name == "code":
        return [path.parent.parent], False
    if path.suffix.lower() == ".cue":
        names = re.findall(r'^\s*FILE\s+"([^"]+)"', path.read_text(errors="replace"), re.M)
        sbi = path.with_suffix(".sbi")
        return [path] + [path.parent / n for n in names] + ([sbi] if sbi.exists() else []), False
    return [path], False


def main():
    home = Path.home()
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--data", type=Path, default=home / ".local/share/marquee")
    parser.add_argument("--root", type=Path, default=home / "Games/Marquee")
    args = parser.parse_args()

    db = sqlite3.connect(f"file:{args.data / 'library.db'}?mode=ro", uri=True)
    rows = db.execute(
        "select e.system, coalesce(e.display_title, e.scan_title), m.serial, "
        "cast(m.path as text) from media m join editions e on e.id = m.edition_id "
        "order by e.system, 2"
    )
    games = collections.OrderedDict()
    for system, title, serial, path in rows:
        if system in KEPT_ELSEWHERE:
            continue
        game = games.setdefault((system, clean(title)), {"ids": [], "paths": []})
        if serial and serial.replace("_", "-").replace(".", "") not in game["ids"]:
            game["ids"].append(serial.replace("_", "-").replace(".", ""))
        game["paths"].append(Path(path))

    counts = collections.Counter()
    problems = []
    taken = {}
    for (system, title), game in games.items():
        name = f"{title} [{game['ids'][0]}]" if game["ids"] else title
        target = args.root / "library" / system / name
        if target in taken:
            problems.append(f"two games want {target}")
        taken[target] = True
        print(f"\n{system}/{name}/game/")
        for path in game["paths"]:
            found, link = sources(system, path)
            for source in found:
                if not source.exists():
                    problems.append(f"missing: {source}")
                note = "   (emulator keeps a link)" if link else ""
                print(f"    {str(source).replace(str(home), '~', 1)}{note}")
                counts["linked installs" if link else "moves"] += 1
        counts["games"] += 1

    print(f"\n{counts['games']} games, {counts['moves']} moves, "
          f"{counts['linked installs']} installs that keep a link")
    for problem in problems:
        print("PROBLEM:", problem)


if __name__ == "__main__":
    main()
