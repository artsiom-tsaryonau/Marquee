#!/usr/bin/env python3
"""Move console games into one folder per game. See docs/STORAGE_LAYOUT.md.

    scripts/library-layout.py plan  [--system ID]...     list the moves (default)
    scripts/library-layout.py apply [--system ID]...     move them
    scripts/library-layout.py rollback JOURNAL           undo an apply

Each game goes to <root>/library/<system>/<Title [ID]>/game/ by rename, and the
library's paths are rewritten. `apply` takes Marquee's own lock, backs up
library.db and writes a journal in <root>/.storage/. A PSN or Vita install moves
too, and its emulator keeps a link to it. Neo Geo's BIOS moves to
<root>/system/neogeo/bios and is hard linked beside each set.
"""
import argparse
import collections
import fcntl
import json
import os
import re
import sqlite3
import sys
import time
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
    # A disc key is read from beside the image.
    keys = [path.with_suffix(end) for end in (".dkey", ".key")]
    return [path] + [k for k in keys if k.is_file()], False


def read_games(db, systems):
    """Games by folder: one per edition, and one for the discs of a set."""
    rows = db.execute(
        "select e.system, coalesce(e.display_title, e.scan_title), m.serial, "
        "m.id, m.path, e.id from media m join editions e on e.id = m.edition_id "
        "order by e.system, 2"
    )
    games = collections.OrderedDict()
    for system, title, serial, media, path, edition in rows:
        if system in KEPT_ELSEWHERE or (systems and system not in systems):
            continue
        # Two releases of one title (disc and demo) stay apart.
        one = clean(title) if re.search(r"\(Disc \d+\)", title) else edition
        game = games.setdefault((system, one), {"title": clean(title), "ids": [], "media": []})
        ident = (serial or "").replace("_", "-").replace(".", "")
        if ident and ident not in game["ids"]:
            game["ids"].append(ident)
        game["media"].append((media, os.fsdecode(path)))
    return games


def busy_jobs(data):
    """Manager preparations that have not reached the library yet."""
    jobs = data / "manager" / "jobs.db"
    if not jobs.exists():
        return 0
    db = sqlite3.connect(f"file:{jobs}?mode=ro", uri=True)
    try:
        return db.execute("select count(*) from jobs where "
                          "json_extract(payload, '$.state') != 'registered'").fetchone()[0]
    finally:
        db.close()


def build_plan(db, root, systems, data):
    """Moves (source -> destination), new media paths, links to make, and what is
    left alone. A link is (path, target, "soft" or "hard")."""
    moves, paths, links, left, problems = {}, {}, [], [], []
    targets = set()
    busy = busy_jobs(data)
    for (system, _), game in read_games(db, systems).items():
        title = game["title"]
        name = f"{title} [{game['ids'][0]}]" if game["ids"] else title
        target = root / "library" / system / name
        if target in targets:
            problems.append(f"two games want {target}")
        targets.add(target)
        for media, recorded in game["media"]:
            real = Path(os.path.realpath(recorded))
            if not real.exists():
                problems.append(f"missing: {recorded}")
                continue
            inside = real.relative_to(target).parts if real.is_relative_to(target) else ()
            if inside and inside[0].startswith("game") and len(inside) > 1:
                continue  # already in game/
            if busy and {"managed-installations", "installations"} & set(real.parts):
                left.append(f"{system}/{name}: a manager job is still unfinished")
                continue
            found, link = sources(system, real)
            if link:
                # The files move; the emulator, and so the library, keep the path.
                if found[0].exists() and not found[0].is_symlink():
                    moves[found[0]] = target / "game"
                    links.append((found[0], target / "game", "soft"))
                continue
            folder = found[0] if found[0].is_dir() else None
            for source in found:
                if source == target:
                    # The title folder holds the game itself: step aside, move in.
                    aside = target.with_name(target.name + ".moving")
                    moves[source], moves[aside] = aside, target / "game"
                elif not source.exists():
                    problems.append(f"missing: {source}")
                elif folder:
                    # game, game-UPDATE, game-patch: the names shadPS4 pairs up.
                    moves[source] = target / ("game" + source.name[len(folder.name):])
                else:
                    moves[source] = target / "game" / source.name
            new = target / "game" / (real.relative_to(folder) if folder else real.name)
            paths[media] = (recorded, str(new))
            if system == "neogeo":
                # FBNeo wants the BIOS beside the set: one file, hard linked.
                bios = root / "system" / "neogeo" / "bios" / "neogeo.zip"
                beside = real.parent / "neogeo.zip"
                if beside.is_file() and not bios.exists():
                    moves[beside] = bios
                if beside.is_file() or bios.exists():
                    links.append((target / "game" / "neogeo.zip", bios, "hard"))
                else:
                    problems.append(f"missing: neogeo.zip for {name}")
    destinations = collections.Counter(moves.values())
    problems += [f"two files want {d}" for d, n in destinations.items() if n > 1]
    problems += [f"already there: {d}" for s, d in moves.items()
                 if d.exists() and d != s and d not in moves]
    return moves, paths, links, left, problems


def lock(data):
    handle = open(data / "instance.lock", "a+")
    try:
        fcntl.flock(handle, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except OSError:
        sys.exit("Marquee is using this library; close it and try again")
    return handle


def rename(source, destination):
    if destination.exists() or destination.is_symlink():
        raise FileExistsError(destination)
    destination.parent.mkdir(parents=True, exist_ok=True)
    os.rename(source, destination)


def make_link(path, target, kind):
    path, target = Path(path), Path(target)
    path.parent.mkdir(parents=True, exist_ok=True)
    if kind == "hard":
        os.link(target, path)
    else:
        path.symlink_to(target)


def drop_links(links):
    for path, _, kind in links:
        path = Path(path)
        if path.is_symlink() or kind == "hard" and path.is_file():
            path.unlink()


def undo_moves(done):
    for source, destination in reversed(done):
        source, destination = Path(source), Path(destination)
        if destination.exists() and not source.exists():
            rename(destination, source)
            for parent in destination.parents[:2]:
                if parent.is_dir() and not any(parent.iterdir()):
                    parent.rmdir()


def apply(data, root, systems):
    held = lock(data)
    db = sqlite3.connect(data / "library.db")
    moves, paths, links, left, problems = build_plan(db, root, systems, data)
    if problems:
        sys.exit("\n".join(["Nothing moved:"] + problems))
    if not moves:
        print("Nothing to move")
        return None
    for source, destination in moves.items():
        if not source.exists():
            continue  # made by an earlier move in this run
        anchor = next(p for p in destination.parents if p.exists())
        if source.stat().st_dev != anchor.stat().st_dev:
            sys.exit(f"Nothing moved: {source} is on another filesystem")

    store = root / ".storage"
    store.mkdir(parents=True, exist_ok=True)
    stamp, count = time.strftime("%Y%m%d-%H%M%S"), 1
    while (store / f"layout-{stamp}.json").exists():
        # A second run in the same second must not overwrite the first one's undo.
        count += 1
        stamp = f"{stamp.rsplit('.', 1)[0]}.{count}"
    backup = sqlite3.connect(store / f"library-{stamp}.db")
    db.backup(backup)
    backup.close()

    touched = sorted({system for (system,) in db.execute(
        "select e.system from media m join editions e on e.id = m.edition_id "
        f"where m.id in ({','.join('?' * len(paths))})", list(paths))})
    columns = "id, path, kind, label, last_scan_at, system"
    old_roots = [
        row for row in db.execute(f"select {columns} from library_roots")
        if row[5] in touched and "imported-roms" in os.path.realpath(os.fsdecode(row[1])) + "/"
        or row[5] in touched and os.path.realpath(os.fsdecode(row[1])) == str(root / "library" / "ps5")
    ]
    as_text = lambda value: os.fsdecode(value) if isinstance(value, bytes) else value
    journal = store / f"layout-{stamp}.json"
    record = {
        "data": str(data),
        "moves": [[str(s), str(d)] for s, d in moves.items()],
        "media": paths,
        "roots_removed": [[as_text(v) for v in row] for row in old_roots],
        "roots_added": [],
        "links": [[str(p), str(t), k] for p, t, k in links],
    }
    journal.write_text(json.dumps(record, indent=2))

    done = []
    try:
        for source, destination in moves.items():
            rename(source, destination)
            done.append((source, destination))
        for link in links:
            make_link(*link)
        with db:
            for media, (_, new) in paths.items():
                db.execute("update media set path = ? where id = ?", (os.fsencode(new), media))
            removed = {row[0] for row in old_roots}
            db.executemany("delete from library_roots where id = ?", [(i,) for i in removed])
            for system in touched:
                folder = str(root / "library" / system)
                if any(os.fsdecode(p) == folder for (p,) in db.execute("select path from library_roots")):
                    continue
                label = next((row[3] for row in old_roots if row[5] == system), None)
                ident = f"layout-{stamp}-{system}"
                db.execute(f"insert into library_roots ({columns}) values (?,?,?,?,?,?)",
                           (ident, os.fsencode(folder), "folder", label, None, system))
                record["roots_added"].append(ident)
        journal.write_text(json.dumps(record, indent=2))
    except BaseException:
        drop_links(links)
        undo_moves(done)
        raise
    finally:
        db.close()
        held.close()
    print(f"Moved {len(moves)} files and folders for {len(paths)} library entries")
    for line in left:
        print("left in place:", line)
    print("Undo with: scripts/library-layout.py rollback", journal)
    return journal


def rollback(journal):
    record = json.loads(Path(journal).read_text())
    data = Path(record["data"])
    held = lock(data)
    drop_links(record.get("links", []))
    undo_moves(record["moves"])
    db = sqlite3.connect(data / "library.db")
    with db:
        for media, (old, _) in record["media"].items():
            db.execute("update media set path = ? where id = ?", (os.fsencode(old), media))
        db.executemany("delete from library_roots where id = ?", [(i,) for i in record["roots_added"]])
        for row in record["roots_removed"]:
            row[1] = os.fsencode(row[1])
            db.execute("insert or ignore into library_roots (id, path, kind, label, "
                       "last_scan_at, system) values (?,?,?,?,?,?)", row)
    db.close()
    held.close()
    print("Moved everything back")


def main(argv=None):
    home = Path.home()
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("command", nargs="?", default="plan", choices=["plan", "apply", "rollback"])
    parser.add_argument("journal", nargs="?")
    parser.add_argument("--system", action="append")
    parser.add_argument("--data", type=Path, default=home / ".local/share/marquee")
    parser.add_argument("--root", type=Path, default=home / "Games/Marquee")
    args = parser.parse_args(argv)

    if args.command == "rollback":
        if not args.journal:
            parser.error("rollback needs the journal file")
        rollback(args.journal)
        return
    if args.command == "apply":
        apply(args.data, args.root, args.system)
        return
    db = sqlite3.connect(f"file:{args.data / 'library.db'}?mode=ro", uri=True)
    moves, paths, _, left, problems = build_plan(db, args.root, args.system, args.data)
    for source, destination in moves.items():
        print(f"{source}\n    -> {destination}".replace(str(home), "~"))
    print(f"\n{len(moves)} moves, {len(paths)} library entries rewritten")
    for line in left:
        print("left in place:", line)
    for line in problems:
        print("PROBLEM:", line)


if __name__ == "__main__":
    main()
