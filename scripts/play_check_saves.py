"""Keep play checks away from the owner's saves.

snapshot OUT  refuse if an emulator is already running, then copy every save
              location that exists into a work folder named in OUT/saves.json.
restore OUT   move what the run left behind into WORK/after, put the originals
              back, then drop the copies. The work folder holds the same record,
              so losing OUT during a run cannot strand the originals.

Work folders sit beside the data folder, on the same disk: reflinks make the
copies nearly free and the restore can rename. /tmp is the wrong place (it is
in memory and filled up). MARQUEE_DATA_DIR overrides the data folder.
"""
import json
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

DATA = Path(os.environ.get("MARQUEE_DATA_DIR", Path.home() / ".local/share/marquee"))
WORK = DATA.parent / "marquee-play-checks"
KEEP_RUNS = 3

# Globs below the data folder: folders, or single files (xemu keeps saves inside
# its virtual hard disk).
SAVES = [
    "azahar/xdg-data/azahar-emu/nand",
    "azahar/xdg-data/azahar-emu/sdmc",
    "blastem/xdg-data/blastem",
    "cemu/xdg-data/Cemu/mlc01/usr/save",
    "dolphin/xdg-data/dolphin-emu/GC",
    "dolphin/xdg-data/dolphin-emu/Wii",
    "duckstation/xdg-config/duckstation/memcards",
    "eden/xdg-data/eden/nand/user/save",
    "eden/xdg-data/eden/nand/system/save",
    "duckstation/xdg-config/duckstation/savestates",
    "fbneo/xdg-data/saves",
    "fbneo/xdg-data/states",
    "kyty-demons-souls/user/_SaveData",
    "kytyps5/user/_SaveData",
    "melonds/xdg-config/melonDS",
    "melonds/xdg-data/saves",
    "melonds/xdg-data/states",
    "order1886/user/home/*/savedata",
    "order1886/user/order1886/savedata",
    "mesen/xdg-config/Mesen2/SaveStates",
    "mesen/xdg-config/Mesen2/Saves",
    "pcsx2/xdg-config/PCSX2/memcards",
    "pcsx2/xdg-config/PCSX2/sstates",
    "ppsspp/xdg-config/ppsspp/PSP/SAVEDATA",
    "rpcs3/xdg-config/rpcs3/dev_hdd0/home/*/savedata",
    "rmg/xdg-data/RMG/Save",
    "rpcs3/xdg-config/rpcs3/dev_hdd0/savedata",
    "shadps4/xdg-data/shadPS4/home/*/savedata",
    "shadps4/xdg-data/shadPS4/home/*/trophy",
    "vita3k/xdg-data/Vita3K/Vita3K/ux0/user/*/savedata",
    "xemu/xdg-data/xemu/xemu/xbox_hdd.qcow2",
    "xemu/xdg-data/xemu/xemu/eeprom.bin",
    "xenia/xdg-data/content",
    "ymir/xdg-data/StrikerX3/Ymir/backup",
]


def running_emulators():
    # Downloaded emulators and local source builds.
    runners = (str(DATA / "runners"), str(DATA / "builds"))
    found = []
    for proc in Path("/proc").iterdir():
        if not proc.name.isdigit():
            continue
        try:
            exe = os.readlink(proc / "exe")
            argv0 = (proc / "cmdline").read_bytes().split(b"\0")[0].decode(errors="replace")
        except OSError:
            continue
        if exe.startswith(runners) or argv0.startswith(runners):
            found.append(f"{proc.name} {argv0}")
    return found


def copy(source: Path, target: Path):
    target.parent.mkdir(parents=True, exist_ok=True)
    # reflink where the filesystem offers it, so large disk images are cheap.
    subprocess.run(["cp", "-a", "--reflink=auto", str(source), str(target)], check=True)


def remove(path: Path):
    if path.is_dir() and not path.is_symlink():
        shutil.rmtree(path)
    else:
        path.unlink(missing_ok=True)


def matches():
    return sorted({str(p.relative_to(DATA)) for pattern in SAVES for p in DATA.glob(pattern)})


def prune(keep: int):
    """Drop old finished runs. A run that still has `before` was not restored, so
    it holds originals and is never removed."""
    finished = sorted(
        (p for p in WORK.iterdir() if p.is_dir() and not (p / "before").exists()),
        key=lambda p: p.stat().st_mtime,
        reverse=True,
    )
    for old in finished[keep:]:
        shutil.rmtree(old, ignore_errors=True)


def snapshot(out: Path):
    busy = running_emulators()
    if busy:
        sys.exit("An emulator is already running; not touching its saves:\n" + "\n".join(busy))
    record = out / "saves.json"
    if record.exists():
        sys.exit(f"{record} exists; use a new --out folder")
    WORK.mkdir(parents=True, exist_ok=True)
    work = Path(tempfile.mkdtemp(prefix=f"{out.name}-", dir=WORK))
    kept = matches()
    try:
        for item in kept:
            copy(DATA / item, work / "before" / item)
    except BaseException:
        shutil.rmtree(work, ignore_errors=True)  # Nothing was touched yet.
        raise
    text = json.dumps({"out": str(out.resolve()), "work": str(work), "items": kept}, indent=1)
    (work / "saves.json").write_text(text)
    record.write_text(text)


def find_record(out: Path):
    """The record in OUT, or the one in the work folder when OUT was deleted."""
    if (out / "saves.json").exists():
        return json.loads((out / "saves.json").read_text())
    for work in WORK.glob("*/before"):
        try:
            record = json.loads((work.parent / "saves.json").read_text())
        except (OSError, ValueError):
            continue
        if record["out"] == str(out.resolve()):
            return record
    sys.exit(f"No record of saved originals for {out}; see {WORK}")


def restore(out: Path):
    record = find_record(out)
    work, kept = Path(record["work"]), record["items"]
    busy = running_emulators()
    if busy:
        sys.exit("An emulator is still running:\n" + "\n".join(busy) + f"\nOriginals: {work}/before")
    try:
        # A rename needs no free space, so a full disk cannot stop this half way.
        for item in matches():
            target = work / "after" / item
            target.parent.mkdir(parents=True, exist_ok=True)
            os.rename(DATA / item, target)
        for item in kept:
            (DATA / item).parent.mkdir(parents=True, exist_ok=True)
            copy(work / "before" / item, DATA / item)
    except (OSError, subprocess.CalledProcessError) as error:
        sys.exit(f"{error}\nOriginals: {work}/before")
    shutil.rmtree(work / "before", ignore_errors=True)
    prune(keep=KEEP_RUNS)


if __name__ == "__main__":
    if len(sys.argv) != 3 or sys.argv[1] not in ("snapshot", "restore"):
        sys.exit(__doc__)
    {"snapshot": snapshot, "restore": restore}[sys.argv[1]](Path(sys.argv[2]))
