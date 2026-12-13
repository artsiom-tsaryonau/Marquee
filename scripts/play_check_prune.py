#!/usr/bin/env python3
"""Delete old play-check output under data/play-checks.

    scripts/play_check_prune.py [--days 7] [--dry-run]

A run that the compatibility registry or a document cites stays, without its
sound and video. Other runs and loose files go once they are older than --days.
A folder holding `before` (saves that were never restored) is never touched.
"""
import argparse
import re
import shutil
import time
from pathlib import Path

MEDIA = {".wav", ".mp4", ".mkv"}


def cited(root):
    texts = [*root.glob("*.md"), *(root / "docs").rglob("*.md"), *(root / "catalog").rglob("*.json"),
             *(root / "catalog").rglob("*.md")]
    names = set()
    for text in texts:
        for name in re.findall(r"data/play-checks/([A-Za-z0-9._-]+)", text.read_text(errors="replace")):
            names.add(name.rstrip("."))
    return names


def newest(path):
    # By files: deleting something from a folder renews the folder's own time.
    files = [f for f in path.rglob("*") if not f.is_dir()] if path.is_dir() else [path]
    return max((f.lstat().st_mtime for f in files or [path]), default=0)


def size(path):
    files = path.rglob("*") if path.is_dir() else [path]
    return sum(f.lstat().st_size for f in files if f.is_file())


def prune(root, days, dry_run=False):
    """Returns (paths removed, bytes) and removes them unless dry_run."""
    folder = root / "data" / "play-checks"
    if not folder.is_dir():
        return [], 0
    keep = cited(root)
    limit = time.time() - days * 86400
    doomed = []
    for entry in sorted(folder.iterdir()):
        if entry.is_symlink():
            continue
        if entry.is_dir() and any(p.name == "before" for p in entry.rglob("before")):
            continue
        if newest(entry) > limit:
            continue
        if entry.name in keep:
            doomed += [p for p in entry.rglob("*") if p.suffix in MEDIA and p.is_file()]
        else:
            doomed.append(entry)
    total = sum(size(p) for p in doomed)
    if not dry_run:
        for path in doomed:
            shutil.rmtree(path) if path.is_dir() else path.unlink()
    return doomed, total


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--days", type=float, default=7)
    parser.add_argument("--dry-run", action="store_true")
    args = parser.parse_args()
    removed, total = prune(Path(__file__).resolve().parents[1], args.days, args.dry_run)
    verb = "would remove" if args.dry_run else "removed"
    print(f"play checks: {verb} {len(removed)} old items, {total / 2**30:.1f} GiB")


if __name__ == "__main__":
    main()
