use super::*;

struct Pc {
    folder: tempfile::TempDir,
    core: Arc<Core>,
}

impl std::ops::Deref for Pc {
    type Target = Arc<Core>;
    fn deref(&self) -> &Arc<Core> {
        &self.core
    }
}

fn pc() -> Pc {
    let folder = tempfile::tempdir().unwrap();
    let core = Core::open_isolated(Some(folder.path().to_path_buf()), false).unwrap();
    let core = Arc::new(core);
    core.devices_turn(true).unwrap();
    Pc { folder, core }
}

impl Pc {
    fn game(&self, id: &str, system: &str, title: &str, serial: Option<&str>, bytes: &[u8]) {
        let file = self.folder.path().join(format!("{id}.rom"));
        fs::write(&file, bytes).unwrap();
        self.with_db(|db| {
            db.conn.execute(
                "INSERT INTO editions(id,system,scan_title,imported_at) VALUES(?1,?2,?3,'2026-01-01')",
                [id, system, title],
            )?;
            let size = bytes.len() as i64;
            db.upsert_media(id, id, "rom", &file, size, 1, serial, serial, None, None)?;
            db.conn
                .execute("UPDATE editions SET media_id=?1 WHERE id=?1", [id])?;
            Ok(())
        })
        .unwrap();
    }

    fn address(&self) -> String {
        format!("127.0.0.1:{}", self.devices_port().unwrap())
    }

    /// What the owner does: look, compare, type the code.
    fn pair(&self, other: &Pc) {
        let look = self.computers_look(&other.address()).unwrap();
        let shown = other.computers_code().unwrap();
        assert_eq!(look.check, shown.check);
        let code = shown.code.unwrap();
        // As people type it.
        let code = format!("{} {}", &code[..3], &code[3..]);
        self.computers_pair(&look.address, &look.fingerprint, &code)
            .unwrap();
    }

    fn titles(&self) -> Vec<String> {
        let games = self.computers_library().unwrap().games;
        let mut titles: Vec<_> = games.into_iter().map(|g| g.about.title).collect();
        titles.sort();
        titles
    }

    fn online(&self) -> Vec<bool> {
        let state = self.computers_state().unwrap();
        state.computers.iter().map(|c| c.online).collect()
    }

    fn id(&self) -> String {
        self.computer_id().unwrap()
    }

    fn client_of(&self, other: &Pc) -> Client {
        let known = self.known_computer(&other.id()).unwrap();
        self.computer_client(&known, known.address.parse().unwrap())
            .unwrap()
    }
}

#[test]
fn three_computers_list_each_others_games_and_keep_them_when_one_is_off() {
    let (a, b, c) = (pc(), pc(), pc());
    a.game("a1", "ps2", "Jak", Some("SCUS-97124"), b"a");
    b.game("b1", "ps2", "Jak and Daxter", Some("SCUS_971.24"), b"b");
    b.game("b2", "gb", "Only on B", None, b"b2");
    c.game("c1", "ps2", "Only on C", Some("SLUS-20001"), b"c");
    a.pair(&b);
    a.pair(&c);
    c.pair(&b);
    for pc in [&a, &b, &c] {
        assert!(pc.computers_round());
    }
    assert_eq!(a.titles(), ["Jak", "Only on B", "Only on C"]);
    assert_eq!(b.titles(), ["Jak and Daxter", "Only on C"]);
    assert_eq!(c.titles(), ["Jak", "Only on B"]);
    for pc in [&a, &b, &c] {
        assert_eq!(pc.online(), [true, true]);
    }
    let library = a.computers_library().unwrap();
    let jak = library.games.iter().find(|g| g.about.title == "Jak");
    let jak = jak.unwrap();
    assert_eq!(jak.local, ["a1"]);
    assert_eq!(jak.copies[0].computer, b.id());

    // Off: still listed, but offline.
    b.devices_turn(false).unwrap();
    a.computers_round();
    assert_eq!(a.titles(), ["Jak", "Only on B", "Only on C"]);
    assert_eq!(a.online(), [false, true]);
    // And after a restart of the program, which remembers nobody as online.
    lock(&a.computers.online).clear();
    assert_eq!(a.titles().len(), 3);

    // On again, on another port and with another game.
    b.game("b3", "gb", "New on B", None, b"b3");
    b.devices_turn(true).unwrap();
    b.computers_round();
    a.computers_round();
    assert_eq!(a.online(), [true, true]);
    assert!(a.titles().contains(&"New on B".to_string()));
}

#[test]
fn the_same_file_is_one_entry_from_the_first_list_on() {
    let (a, b) = (pc(), pc());
    a.game("a1", "gb", "Mario", None, b"the same");
    b.game("b1", "gb", "Mario (World)", None, b"the same");
    a.pair(&b);
    // B has not had a round of its own yet.
    a.computers_round();
    let games = a.computers_library().unwrap().games;
    assert_eq!((games.len(), &games[0].local), (1, &vec!["a1".to_string()]));
}

#[test]
fn a_computer_gets_the_catalogue_and_nothing_a_device_gets() {
    let (a, b) = (pc(), pc());
    b.game("b1", "gb", "Game", None, b"game");
    b.computers_round();
    // A TV's code is not for a computer, nor the other way round.
    let look = a.computers_look(&b.address()).unwrap();
    let code = b.devices_code().unwrap().code.unwrap();
    assert!(b.computers_state().unwrap().code.is_none());
    assert!(a
        .computers_pair(&look.address, &look.fingerprint, &code)
        .is_err());
    let code = b.computers_code().unwrap().code.unwrap();
    assert!(b.devices_state().unwrap().code.is_none());
    let nobody = Client::new(look.address.parse().unwrap(), None, "").unwrap();
    assert!(nobody
        .post("/pair", &json!({"code": code, "name": "TV"}))
        .is_err());

    a.pair(&b);
    let client = a.client_of(&b);
    let answer = client.post("/api/catalogue", &json!({})).unwrap();
    assert_eq!(answer["games"][0]["title"], "Game");
    let text = answer.to_string();
    let folder = b.folder.path().file_name().unwrap().to_str().unwrap();
    assert!(!text.contains(folder), "{text}");
    for command in ["films", "games", "game_play", "library_snapshot", "art_key"] {
        assert!(
            client.post(&format!("/api/{command}"), &json!({})).is_err(),
            "{command}"
        );
    }

    // A TV gets nothing new.
    let code = b.devices_code().unwrap().code.unwrap();
    let paired = nobody
        .post("/pair", &json!({"code": code, "name": "TV"}))
        .unwrap();
    let tv = Client::new(
        look.address.parse().unwrap(),
        None,
        paired["token"].as_str().unwrap(),
    )
    .unwrap();
    assert!(tv.post("/api/films", &json!({})).is_ok());
    for command in ["catalogue", "unpair"] {
        assert!(tv.post(&format!("/api/{command}"), &json!({})).is_err());
    }
    assert!(tv.cover("b1").is_err());
    assert!(nobody.post("/api/catalogue", &json!({})).is_err());
}

#[test]
fn removing_a_computer_ends_it_on_both_sides() {
    let (a, b) = (pc(), pc());
    a.game("a1", "gb", "On A", None, b"a");
    b.game("b1", "gb", "On B", None, b"b");
    a.pair(&b);
    a.computers_round();
    b.computers_round();
    let access = b.client_of(&a);
    // B is off and does not hear of it.
    b.devices_turn(false).unwrap();
    a.computers_remove(&b.id()).unwrap();
    assert!(a.titles().is_empty() && a.computers_state().unwrap().computers.is_empty());
    let refused = access.post("/api/catalogue", &json!({})).unwrap_err();
    assert_eq!(refused.code, "UNAUTHORIZED");
    assert_eq!(b.titles(), ["On A"]);
    b.devices_turn(true).unwrap();
    b.computers_round();
    let state = b.computers_state().unwrap();
    assert!(state.computers[0].ended && !state.computers[0].online);
    assert!(b.titles().is_empty());
    assert!(!b.computer_token_path(&a.id()).exists());
    assert_eq!(
        b.snapshot().unwrap().editions.len(),
        1,
        "no game is touched"
    );

    // Pairing again, from the other side, brings it back.
    b.pair(&a);
    b.computers_round();
    assert_eq!((b.titles(), b.online()), (vec!["On A".into()], vec![true]));
    // B is told when it is on.
    a.computers_remove(&b.id()).unwrap();
    let told = (0..100).any(|_| {
        std::thread::sleep(Duration::from_millis(50));
        b.computers_state().unwrap().computers[0].ended
    });
    assert!(told);
}

#[test]
fn another_computer_at_the_address_is_not_talked_to() {
    let (a, b, c) = (pc(), pc(), pc());
    c.game("c1", "gb", "On C", None, b"c");
    a.pair(&b);
    let known = a.known_computer(&b.id()).unwrap();
    let error = a
        .computer_visit(&known, c.address().parse().unwrap())
        .unwrap_err();
    assert_eq!(error.code, "COMPUTER_OFFLINE");
    assert!(a.titles().is_empty());
    // Not itself, and nothing outside the home network.
    let own = a.computers_look(&a.address()).unwrap();
    assert!(a
        .computers_pair(&own.address, &own.fingerprint, "000000")
        .is_err());
    for address in ["8.8.8.8", "8.8.8.8:47830", "example.org", "", "127.0.0.1:0"] {
        assert!(a.computers_look(address).is_err(), "{address}");
    }
}

#[test]
fn a_computer_with_a_new_address_says_so_itself() {
    let (a, b) = (pc(), pc());
    a.pair(&b);
    b.devices_turn(false).unwrap();
    b.devices_turn(true).unwrap();
    // B still knows where A is, and A hears the new port from it.
    b.computers_round();
    assert_eq!(a.known_computer(&b.id()).unwrap().address, b.address());
}

#[test]
fn covers_come_only_for_games_that_are_not_here() {
    let (a, b) = (pc(), pc());
    let png = b"\x89PNG\r\n\x1a\ncover";
    for (id, serial) in [
        ("b1", "SLUS-20001"),
        ("b2", "SLUS-20002"),
        ("b3", "SLUS-20003"),
    ] {
        b.game(id, "ps2", id, Some(serial), b"disc");
        let cover = b.folder.path().join(format!("{id}.png"));
        // The third one is no picture.
        let bytes: &[u8] = if id == "b3" { b"<html>" } else { png };
        fs::write(&cover, bytes).unwrap();
        b.with_db(|db| {
            db.conn.execute(
                "INSERT INTO artwork(edition_id,kind,path,source,fetched_at) VALUES(?1,'cover',?2,'test','2026-01-01')",
                [id, cover.to_str().unwrap()],
            )?;
            Ok(())
        })
        .unwrap();
    }
    a.game("a1", "ps2", "Same as b1", Some("SLUS-20001"), b"disc");
    a.pair(&b);
    a.computers_round();
    let covers: Vec<_> = a
        .computers_library()
        .unwrap()
        .games
        .into_iter()
        .map(|g| (g.copies[0].game.clone(), g.cover_path))
        .collect();
    assert_eq!(covers.len(), 3);
    for (game, cover) in covers {
        assert_eq!(cover.is_some(), game == "b2", "{game}");
        if let Some(cover) = cover {
            assert_eq!(fs::read(cover).unwrap(), png);
        }
    }
    a.computers_remove(&b.id()).unwrap();
    assert!(a.stored_covers().is_empty());
}

#[test]
fn the_owner_links_and_unlinks_copies() {
    let (a, b) = (pc(), pc());
    a.game("a1", "n64", "Zelda (packed)", None, b"zip");
    a.game("a2", "gb", "Other", None, b"other");
    b.game("b1", "n64", "Zelda", None, b"rom");
    a.pair(&b);
    a.computers_round();
    let place = |computer: &str, game: &str| Place {
        computer: computer.into(),
        game: game.into(),
    };
    let there = place(&b.id(), "b1");
    let locals = || a.computers_library().unwrap().games[0].local.clone();
    assert!(locals().is_empty(), "a similar title is not enough");
    assert!(a.computers_link(place("", "a2"), there.clone()).is_err());
    assert!(a.computers_link(place("", "gone"), there.clone()).is_err());
    a.computers_link(place("", "a1"), there.clone()).unwrap();
    assert_eq!(locals(), ["a1"]);
    let library = a.computers_library().unwrap();
    assert!(library.games[0].copies[0].linked);
    assert_eq!(library.linked, ["a1"]);
    a.computers_unlink(place("", "a1")).unwrap();
    assert!(locals().is_empty());
}

#[test]
fn two_systems_of_one_computer_are_shown_as_one() {
    let (a, b, c) = (pc(), pc(), pc());
    a.pair(&b);
    a.pair(&c);
    let same =
        |state: Computers| -> Vec<_> { state.computers.into_iter().map(|c| c.same_as).collect() };
    let state = a.computers_same(&c.id(), Some(&b.id())).unwrap();
    assert_eq!(same(state), [None, Some(b.id())]);
    assert!(a.computers_same(&b.id(), Some(&c.id())).is_err());
    assert!(a.computers_same(&b.id(), Some(&b.id())).is_err());
    // Without the first one, the other stands alone again.
    let state = a.computers_remove(&b.id()).unwrap();
    assert_eq!(same(state), [None]);
}

#[test]
fn copies_match_by_serial_or_content_and_never_by_title() {
    let game = |id: &str, system: &str, serial: Option<&str>, hash: Option<&str>| Listing {
        id: id.into(),
        system: system.into(),
        title: "Tetris".into(),
        serial: serial.map(str::to_string),
        hash: hash.map(str::to_string),
        ..Listing::default()
    };
    let own = [
        game("a1", "gb", None, Some("x")),
        game("a2", "ps1", Some("SLUS-00001"), None),
        game("a3", "ds", Some("0000"), None),
    ];
    let lists = [(
        "b".to_string(),
        vec![
            game("b1", "gb", None, Some("x")),
            // Another system, another game.
            game("b2", "gbc", None, Some("x")),
            game("b3", "ps2", Some("SLUS-00001"), None),
            game("b4", "ds", Some("0000"), None),
            game("b5", "ps1", Some("slus_000.01"), None),
        ],
    )];
    let found: Vec<_> = merge(&own, &lists, &[])
        .into_iter()
        .map(|g| (g.copies[0].game.clone(), g.local))
        .collect();
    let own = |id: &str| vec![id.to_string()];
    assert_eq!(
        found,
        [
            ("b1".into(), own("a1")),
            ("b5".into(), own("a2")),
            ("b2".into(), vec![]),
            ("b3".into(), vec![]),
            ("b4".into(), vec![]),
        ]
    );
}

#[test]
fn a_strange_list_is_not_taken_over() {
    let good = Listing {
        id: "a-1".into(),
        system: "gb".into(),
        title: "Game".into(),
        ..Listing::default()
    };
    assert!(good.valid());
    let bad = |change: fn(&mut Listing)| {
        let mut game = good.clone();
        change(&mut game);
        assert!(!game.valid());
    };
    bad(|g| g.id = "../secret".into());
    bad(|g| g.id = "a?b".into());
    bad(|g| g.id.clear());
    bad(|g| g.title = "x".repeat(2000));
    bad(|g| g.genre = Some("x".repeat(2000)));
    bad(|g| g.system.clear());
}

#[test]
fn a_search_finds_marquee_and_ignores_other_answers() {
    let a = pc();
    let port = a.devices_port().unwrap();
    let ip = crate::devices::own_address().unwrap_or(Ipv4Addr::LOCALHOST.into());
    let mut found = Vec::new();
    // The search answer starts a moment after the port is known.
    for _ in 0..10 {
        found = search(&[(ip, port).into()]);
        if !found.is_empty() {
            break;
        }
    }
    assert_eq!(found.len(), 1);
    assert!(found[0].address.ends_with(&format!(":{port}")));
}

#[test]
fn films_and_music_of_other_computers_are_listed_with_their_disk() {
    let (a, b) = (pc(), pc());
    let film = |pc: &Pc, title: &str, episode: Option<u32>, here: bool| {
        let folder = pc.folder.path().join("films");
        fs::create_dir_all(&folder).unwrap();
        let file = folder.join(format!("{title} {episode:?}.mkv"));
        if here {
            fs::write(&file, b"film").unwrap();
        }
        pc.with_db(|db| {
            db.conn.execute(
                "INSERT INTO film_items(id,path,folder,title,season,episode,size,modified,duration,width,height,video,audio,hdr)
                 VALUES(?1,?2,?3,?4,?5,?5,4,1,60,640,480,'h264','aac',0)",
                params![format!("{title}{episode:?}"), file.to_str(), folder.to_str(), title, episode],
            )?;
            Ok(())
        })
        .unwrap();
    };
    film(&a, "Moon Film", None, true);
    film(&b, "moon film", None, true);
    film(&b, "Moon Show", Some(1), true);
    film(&b, "Deleted", None, false);
    b.with_db(|db| {
        db.conn.execute_batch(
            "INSERT INTO music_albums(id,title,artist,source_url) VALUES('m','Moon Songs','Band',''),('n','Wish','','');
             INSERT INTO music_tracks(id,album_id,title,media,position) VALUES('t','m','One','x.mp3',1);",
        )?;
        Ok(())
    })
    .unwrap();
    a.pair(&b);
    a.computers_round();
    let shared = a.computers_media().unwrap();
    let films: Vec<_> = shared
        .films
        .iter()
        .map(|f| (f.about.title.as_str(), f.here, f.about.away))
        .collect();
    assert_eq!(
        films,
        [("moon film", true, false), ("Moon Show", false, false)]
    );
    assert!(shared.films[1].place.is_some() && shared.films[1].about.bytes == 4);
    assert_eq!(shared.albums.len(), 1);
    assert_eq!(shared.albums[0].about.songs, 1);
    // No paths go to another computer.
    let answer = b.computer_catalogue(&a.id(), "", "").unwrap().to_string();
    assert!(answer.contains("Moon Show") && !answer.contains("mkv") && !answer.contains("films/"));

    // The disk goes away: still listed. Then the computer goes away: still listed.
    fs::remove_dir_all(b.folder.path().join("films")).unwrap();
    b.with_db(|db| {
        db.conn.execute("UPDATE drives SET id='0'", [])?;
        Ok(())
    })
    .unwrap();
    a.computers_round();
    let away = |a: &Pc| {
        let films = a.computers_media().unwrap().films;
        films.iter().filter(|f| f.about.away).count()
    };
    assert_eq!(away(&a), 3);
    b.devices_turn(false).unwrap();
    a.computers_round();
    assert_eq!(away(&a), 3);
    a.computers_remove(&b.id()).unwrap();
    assert!(a.computers_media().unwrap().films.is_empty());
}
