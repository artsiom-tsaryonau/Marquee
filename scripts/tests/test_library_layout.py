import contextlib
import importlib.util
import io
import sqlite3
import tempfile
import unittest
from pathlib import Path

SPEC = importlib.util.spec_from_file_location(
    "library_layout", Path(__file__).parents[1] / "library-layout.py")
layout = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(layout)


class LayoutTest(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        base = Path(temporary.name)
        self.root, self.data = base / "Games", base / "data"
        self.data.mkdir()
        old = self.root / "library/imported-roms"
        (old / "snes").mkdir(parents=True)
        (old / "ps1/disc").mkdir(parents=True)
        game = old / "ps4/Stray [CUSA1]"
        game.mkdir(parents=True)
        (game.parent / "Stray [CUSA1]-UPDATE").mkdir()
        (old / "snes/Yoshi.sfc").write_text("y")
        (old / "snes/Yoshi.dkey").write_text("k")
        (old / "ps1/disc/A.cue").write_text('FILE "A.bin" BINARY\n')
        (old / "ps1/disc/A.bin").write_text("a")
        (game / "eboot.bin").write_text("s")
        self.link = base / "roms"
        self.link.symlink_to(old)
        db = sqlite3.connect(self.data / "library.db")
        db.executescript(
            "create table editions(id text, system text, scan_title text, display_title text);"
            "create table media(id text, edition_id text, path blob, serial text);"
            "create table library_roots(id text primary key, path blob unique, kind text,"
            " label text, last_scan_at text, system text);")
        for ident, system, title, path in [
                ("1", "snes", "Yoshi", "snes/Yoshi.sfc"),
                ("2", "ps1", "A", "ps1/disc/A.cue"),
                ("3", "ps4", "Stray", "ps4/Stray [CUSA1]/eboot.bin")]:
            db.execute("insert into editions values (?,?,?,null)", (ident, system, title))
            db.execute("insert into media values (?,?,?,null)",
                       (ident, ident, bytes(self.link / path)))
            db.execute("insert into library_roots values (?,?,'folder',null,null,?)",
                       (ident, bytes(self.link / system), system))
        db.commit()
        db.close()

    def state(self):
        db = sqlite3.connect(self.data / "library.db")
        rows = (sorted(db.execute("select id, path from media")),
                sorted(db.execute("select path, system from library_roots")))
        db.close()
        files = sorted(str(p.relative_to(self.root)) for p in self.root.rglob("*")
                       if p.is_file() and ".storage" not in p.parts)
        return rows, files

    def test_apply_then_rollback_restores_everything(self):
        before = self.state()
        with contextlib.redirect_stdout(io.StringIO()):
            journal = layout.apply(self.data, self.root, None)
        (media, roots), files = self.state()
        self.assertEqual(files, [
            "library/ps1/A/game/A.bin", "library/ps1/A/game/A.cue",
            "library/ps4/Stray/game/eboot.bin", "library/snes/Yoshi/game/Yoshi.dkey", "library/snes/Yoshi/game/Yoshi.sfc"])
        self.assertTrue((self.root / "library/ps4/Stray/game-UPDATE").is_dir())
        self.assertTrue(all(Path(p.decode()).is_file() for _, p in media))
        self.assertEqual([s for _, s in roots], ["ps1", "ps4", "snes"])
        with contextlib.redirect_stdout(io.StringIO()):
            layout.rollback(journal)
        self.assertEqual(self.state(), before)

    def test_installs_keep_a_link_and_neogeo_keeps_its_bios(self):
        game = self.data / "rpcs3/dev_hdd0/game/NP1/USRDIR"
        game.mkdir(parents=True)
        (game / "EBOOT.BIN").write_text("e")
        neogeo = self.root / "library/imported-roms/neogeo"
        neogeo.mkdir()
        (neogeo / "kof.zip").write_text("k")
        (neogeo / "neogeo.zip").write_text("b")
        db = sqlite3.connect(self.data / "library.db")
        for ident, system, title, path in [
                ("4", "ps3", "Psn", game / "EBOOT.BIN"), ("5", "neogeo", "Kof", self.link / "neogeo/kof.zip")]:
            db.execute("insert into editions values (?,?,?,null)", (ident, system, title))
            db.execute("insert into media values (?,?,?,null)", (ident, ident, bytes(path)))
        db.commit()
        db.close()
        before = self.state()
        with contextlib.redirect_stdout(io.StringIO()):
            journal = layout.apply(self.data, self.root, ["ps3", "neogeo"])
        self.assertTrue(game.parent.is_symlink())
        self.assertEqual((game / "EBOOT.BIN").read_text(), "e")
        self.assertTrue((self.root / "library/ps3/Psn/game/USRDIR/EBOOT.BIN").is_file())
        beside = self.root / "library/neogeo/Kof/game/neogeo.zip"
        self.assertTrue(beside.samefile(self.root / "system/neogeo/bios/neogeo.zip"))
        with contextlib.redirect_stdout(io.StringIO()):
            layout.rollback(journal)
        self.assertFalse(game.parent.is_symlink())
        self.assertEqual(self.state(), before)

    def test_two_releases_of_a_title_get_their_own_folders(self):
        db = sqlite3.connect(self.data / "library.db")
        db.execute("insert into editions values ('6','snes','Yoshi',null)")
        (self.root / "library/imported-roms/snes/Demo.sfc").write_text("d")
        db.execute("insert into media values ('6','6',?,'DEMO')",
                   (bytes(self.link / "snes/Demo.sfc"),))
        db.commit()
        db.close()
        with contextlib.redirect_stdout(io.StringIO()):
            layout.apply(self.data, self.root, ["snes"])
        _, files = self.state()
        self.assertIn("library/snes/Yoshi/game/Yoshi.sfc", files)
        self.assertIn("library/snes/Yoshi [DEMO]/game/Demo.sfc", files)

    def test_a_title_folder_that_holds_the_game_gets_a_game_folder(self):
        title = self.root / "library/ps5/Big [ID1]"
        title.mkdir(parents=True)
        (title / "eboot.bin").write_text("e")
        db = sqlite3.connect(self.data / "library.db")
        db.execute("insert into editions values ('9','ps5','Big',null)")
        db.execute("insert into media values ('9','9',?,'ID1')", (bytes(title / "eboot.bin"),))
        db.commit()
        db.close()
        before = self.state()
        with contextlib.redirect_stdout(io.StringIO()):
            journal = layout.apply(self.data, self.root, ["ps5"])
        self.assertEqual([p.name for p in title.iterdir()], ["game"])
        self.assertTrue((title / "game/eboot.bin").is_file())
        with contextlib.redirect_stdout(io.StringIO()):
            layout.rollback(journal)
        self.assertEqual(self.state(), before)

    def test_runs_in_one_second_keep_their_own_journals(self):
        with contextlib.redirect_stdout(io.StringIO()):
            first = layout.apply(self.data, self.root, ["snes"])
            second = layout.apply(self.data, self.root, ["ps4"])
        self.assertNotEqual(first, second)

    def test_apply_refuses_while_the_library_is_in_use(self):
        held = layout.lock(self.data)
        self.addCleanup(held.close)
        with self.assertRaises(SystemExit):
            layout.apply(self.data, self.root, ["snes"])
        self.assertTrue((self.root / "library/imported-roms/snes/Yoshi.sfc").is_file())


if __name__ == "__main__":
    unittest.main()
