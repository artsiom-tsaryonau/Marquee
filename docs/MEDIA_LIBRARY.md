# Marquee media library and remote playback

### Films and series — 2026-12-23

**Media > Films** plays films and series from the owner's own folders
(`crates/core/src/films.rs`). Files are read where they are; nothing is copied,
renamed or deleted. Title, year and episode come from the name ("Film (2001).mkv",
"Show S01E02.mkv", `Show/Season 1/S01E02.mkv`). Position and watched state are
kept, also while a disk is not connected.

- **Playback.** MP4 with H.264 and WebM play as they are. Anything else is
  converted by ffmpeg while it plays (HEVC, HDR to SDR, AC-3 sound); an H.264
  picture is copied, not re-encoded, when played from the start.
- **Copied DVDs** (`crates/core/src/dvd.rs`). A `VIDEO_TS` folder is read by its `.IFO`
  files: every title of ten minutes or more is listed, or the longest one. "Play all"
  and titles that repeat are left out. A folder such as `Show/SHOW_DISC2` becomes season 2
  of "Show". The parts of the `.VOB` files go to ffmpeg as one list, so sound tracks,
  subtitles and searching work as for a file. A DVD always converts, and it cannot be sent
  to another device yet. Copies with their protection still on do not play.
- **Enhance** doubles the height, up to 4K, with the ArtCNN C4F16 neural upscaler
  (MIT, `catalog/shaders/`) for sources up to 1080p. On this PC 1080p to 4K ran
  at 1.95 times real time with a PS5 game running beside it; the larger C4F32 at
  0.85 was too slow.
- **ffmpeg** is Jellyfin's portable build 8.1.3-2 (60 MB, pinned by SHA-256),
  downloaded to `<data>/film-tools/` on first use: Fedora's has no HEVC decoder.
- **Posters, descriptions, episode names and trailers** come from Cinemeta, the
  public catalogue behind Stremio: no account or key
  (`crates/core/src/film_info.rs`). They are looked up in the background, twelve
  titles at a time, after the films are on screen, and kept on disk; a match needs
  the same title and, if the name has one, the year. In a test library of six
  titles the films showed after 0.1 s and the posters after 0.9 s. Marquee sends
  the titles without anything that identifies the owner.
- **Wide pictures** (2026-12-24): a picture that fills the screen, the title in the
  film's own letters and a picture of every episode, for the TV and phone app. They are
  fetched when a screen first shows them and then kept on disk. Episodes also have
  their description.
- **Recently added** goes by the day a film came into the library. For a folder that
  is new, and for films from before 2026-12-24, it is the file's own date.
- **For looking for a place** (`film_previews.rs`): sheets of 60 small pictures, one for
  every ten seconds, made when a player asks. Only key frames are read; ten minutes of a
  1080p film took 0.9 s. They are kept in the cache, 2 GB at most.
- **What can be skipped** (`film_marks.rs`): recap, opening and credits come from the
  file's chapter names. Without them, an episode's sound is compared with two others of
  its season; music that repeats is the opening or the credits. Checked with generated
  episodes: found within two seconds, in 0.2 s. Not checked with a real series.
- **Popular films and series** are refreshed daily and mark what is already in
  the library.
- Checked in Chrome with generated films: copied, converted (HEVC) and direct
  play, seeking and Enhance. Not checked: a real film library, HDR by eye, the
  desktop window (WebKit).

The player offers the file's audio tracks and its subtitles, including `Film.en.srt`
next to `Film.mkv` (srt, ass, ssa, vtt, smi, sub, jss, stl, rt, sup, idx). Text in an
older encoding, such as Cyrillic Windows-1251, is recognised. Subtitles stored as
pictures (Blu-ray and DVD discs) are drawn into the video while it is converted.
Styled ASS subtitles show their text without the styling.

**Write with AI** makes subtitles from the speech, on this computer. The first use
downloads Whisper large-v3-turbo and the program that runs it (fixed versions with
checked SHA-256) into the data folder. It uses a quarter of the processor at low
priority and leaves the graphics card to games and Enhance: about four minutes of film
per minute. Lines appear while it works and are kept for next time. Checked with English speech.
They are in the language spoken; translation is not there yet.

Films move between the owner's devices over the [local transfers](TORRENTS.md) that
games use. A first scan reads up to twelve files at once: 400 small test films took
0.3 s instead of 2.6 s, and a repeated scan a few milliseconds.

Not there yet: a corrected match by hand. The app for TVs and phones is ML9.

### Own videos — 2026-12-29

**Media > Videos** plays the owner's recordings, renders and clips from their own folders
(`crates/core/src/videos.rs`), the way Music plays songs. Files are read where they are.

- **Albums.** Every folder with videos is an album, and lists the folders inside it. **New album** makes one of your own
  from any of them; its videos can be reordered and removed. A video can be renamed in
  Marquee; its file keeps its name.
- **Folders → Change location** is for a folder that was moved or renamed: names, albums
  and progress stay.
- **Versions** (`videoVersions.ts`). `delos-battle.mp4`, `delos-battle-small.mp4` and
  `delos-battle-cartoon.mp4` are one video with three versions: same folder, same name but
  for the version words, and a length within half a second. Known words are sizes
  (`1080p`, `4k`), copies (`small`, `whatsapp`, `telegram`, `web`, `preview`,
  `compressed`) and looks (`cartoon`, `gacha`, `anime`, `realistic`, `clay`, `silent`,
  `subtitled` and similar). The best file plays first; the player's version list changes
  it at the same second, and later videos use the same version when they have it.
- **Playing.** The next video starts by itself, also in fullscreen. Repeat (off, all, this
  video), shuffle, next and previous are in the player and on the media keys. Videos of
  ten minutes or more go on where they were stopped; shorter ones start at the beginning.
- They use the films' player and converter, so every format plays, with Enhance and
  subtitles. They are **not** films: their names are not sent to Cinemeta, and they do not
  appear in Films, in the TV and phone apps or on other computers. A folder is either in
  Films or in Videos.
- Trailers and extras of games are below, under **Videos of your games**.
- Checked in the desktop window with the owner's 25 videos: scan, pictures, versions, next
  by itself, fullscreen, repeat one, own album.

### Soundtrack acquisition and UX audit — 2026-11-30

Music now offers explicit **Download audio** for individual YouTube videos and
tracks selected from playlist previews. Video source links remain links. Audio
jobs run on the Marquee host, show status/cancel/errors, and import MP3 with
available embedded metadata/artwork into the existing local player. New local
imports prefer embedded track titles. Host ffmpeg is required. Jobs are not a
restart-resumable bulk download queue. See the [audit and collection inventory](UX_MEDIA_AUDIT_2026-11-30.md)
for supported fields, limits, testing and remaining live acceptance.

Videos collections offer **Link video** for YouTube watch/youtu.be URLs. Linked
videos open on YouTube and do not become local streams or video downloads.
Collection titles, linked game covers, spoiler flags and removal work as usual.

Updated 2026-10-25. Owner-selected direction: Marquee hosts its own remote media
library with a Jellyfin-like experience alongside games. This is a roadmap;
the implemented OST player serves local desktop/browser use, not remote accounts
or a production LAN media service.

### Unified Media navigation and styling — 2026-11-29

The navigation rail has one **Media** destination, with **Music**, **Images** and
**Videos** tabs. Music opens first for the global library; game details retain
**Soundtrack**, **Images** and **Videos**. Existing Music routes open the Music
tab inside Media, and the persistent player remains available across navigation.

All three browsers share header and search components and common browse styles:
the same heading/description sizes, compact search fields, count captions,
cover grids, card titles, metadata and header action sizes. **Add album** and
**Add collection** use the same primary-button treatment. The underlying album,
gallery and video behaviors are preserved.

### Returning to Media — 2026-11-30

The active Music/Images/Videos tab, each tab's search and selected album or
collection, loaded card batches and scroll position survive navigation away and
back in the current client session. Game media has separate context for each
game. Restoring a collection does not reopen a video or resume playback; the
persistent music player remains independent. Removed selections fall back to
the browser. Reloading or closing the client clears this navigation memory.

### Collection browsing — 2026-11-29

Images and Videos now open a searchable grid of visual collection cards, using
Soundtrack's browse-first layout. Collection cards use the linked game cover
in the same square artwork slot as Soundtrack, preserving its proportions.
A non-spoiler image is used only when no linked game cover is available.
Collection names omit generated prefixes in the UI; stored names, attribution
and game links remain unchanged. Search matches
collection and relevant media titles. Videos excludes image-only collections;
empty collections remain accessible for adding or restoring media.

Opening a card leads to its gallery, with **All collections** restoring the
previous search and card focus. A game's sole collection opens directly. Image
navigation supports previous/next, arrow keys, Escape, fullscreen and focus
restoration. Videos retain the existing player and resume positions. Collection
artwork is used for video-card decoration; it is not presented as a frame from
the video, and browsing does not preload video streams.

Edit/remove, disc browsing, restoring hidden media and unlinking are in options
menus. Linking an existing collection is collapsed until requested. Empty and
search states offer specific next actions. Grids load in batches of 36 collections
and 48 assets, with one non-spoiler preview per visible collection. Backend media
storage behavior is unchanged. Both desktop and browser use this same component. Automated filtering, preview safety, unavailable-media and
URL-retry tests cover the data behavior; live visual acceptance remains pending.

### Gallery reliability and curation — 2026-11-27

Gallery URLs resolve independently for the selected collection and media type.
A failed item retains the healthy previews and offers its own retry action;
image decode failures use the same path. Unavailable images have image-specific
placeholders. Videos no longer request URLs for images in unrelated collections.

Images now carry the same advisory **Contains spoilers** label as videos, both
on thumbnails and in the viewer. Opening remains immediate, following the
owner's advisory-label preference. Edit/remove controls name the asset, and
metadata preview summaries participate in controller spatial navigation.

Removing media from an automatically downloaded collection keeps a hidden asset
record. Refresh respects that removal, including downloads already in flight.
**Restore removed media** restores the saved IDs, captions and spoiler labels
without another provider request. Unlinking a downloaded collection is also
remembered across refreshes; use **Link an existing collection** to reconnect it.
Original files and retained managed copies stay intact. Ordinary local collection
removal retains its existing behavior; managed-cache garbage collection remains
separate work.

## Implemented foundation

The **Media** destination and game-page Media tab hold explicit local extras
(PNG/JPEG/WebP stills and MP4/WebM clips). Disc inspection reads ISO9660 directories
only and copies a selected member; originals stay put. Videos retain a spoiler flag and show a **Contains spoilers** badge at the
top-right; the badge is advisory and does not block playback. Raw M2V cinematics need conversion; audio pairing is not
implemented. This is not films/series identity or a remote media service.

**Music folders** (2026-12-27, `crates/core/src/music_folders.rs`): **Add folder** reads
a folder of music where it is; nothing is copied, moved or written there. Each folder of
songs is an album, and `CD1`/`Disc 2` folders belong to the album above them. Names,
artists, track numbers and lengths come from the files' tags, also old Cyrillic
Windows-1251 ones; the cover is a picture in the folder or in a song. **Scan again** reads
only what changed. When the disk is away, its albums stay listed as unavailable. On an old
USB disk 663 albums with 8,627 songs took 75 seconds the first time and 0.1 seconds after;
the list opens in 0.1 seconds. Not done: albums split over folders with other names.

**One-file albums** (`music_sheet.rs`): when a `.cue` sheet beside a long file names it, the
album shows its songs. A song is cut out as FLAC into the cache when it is first played, so
every device can play it; the album's own file is not changed. **Names** (`music_names.rs`):
years, bit rates and disc numbers added to an album's name are left out, only in Marquee,
and a band spelled with other capitals is one band.

The **Media → Music** tab browses every saved album, including albums
unlinked from games. Search matches album titles, artists and track names. Open
an album for its existing track list, file import and details controls. **Add
album** creates an independent album without a fabricated game link; game OST
tabs can link it later. Album artwork now supports bounded embedded-image reads
on audio import and explicitly chosen local JPEG/PNG images. A linked game's
cover is a labelled fallback, never an asserted release cover. Embedded text
tags on imported audio and release discovery remain ML2 work. The
[soundtrack guide](SOUNDTRACKS.md) owns image limits and precedence.

The player's **Queue** control opens the current selection and upcoming tracks.
Track options offer **Play next** and **Add to queue**. Upcoming tracks can move
earlier/later or be removed without restarting the current audio. Selecting a
queued track plays it; selecting the current one toggles pause. Starting another
album replaces the queue. The queue survives page navigation within this app
session but is not saved across app restarts or shared with another device.

The player occupies a full-width bottom footer with a centered utility row and
volume/device/queue popovers. Its measured height reserves
page space and internal sidebar padding, including narrow layouts. The desktop
rail is flush with the window edges and extends behind the player overlay. **Add games** belongs
to the Games library header; **Big Screen** is in the desktop toolbar at the top
right. Narrow desktop navigation sits above the player, and Big Screen hints
also reserve its height. Rendered desktop/responsive/controller acceptance is
still required; these implementation details do not close ML0 or remote gates.

## Local game extras — current use and limits

Open **Media** in the navigation rail to browse collections independently of
playable games. On a game's details page, its **Media** tab contains **Soundtrack**, **Pictures**
and **Videos** sections. Soundtrack uses the existing album/queue player; Pictures
and Videos show linked collections filtered by media type. Create a collection there, or link an existing one. Unlinking keeps
the collection in Media; it never creates or removes a game installation.

- **Add files** copies explicitly chosen PNG/JPEG/WebP images and MP4/WebM videos.
  Originals stay untouched. Up to 20 files and 2 GiB per batch; images are limited
  to 16 MiB, bounded to 8192 pixels per side/256 MiB decoded allocation, then
  normalized to PNG at a maximum 2560 pixels per side without upscaling.
- **Browse disc** reads ISO9660 primary directories, including level-3 split
  extents, without mounting or scanning game payloads. A size/mtime/directory
  signature binds selected imports to the inspected image; it is not a content
  authenticity hash. Only a selected member is streamed into managed storage.
  Limits: depth 8, 512 directories, 20,000 directory records, 16 MiB total
  directory data and 2,000 media candidates. Unsupported layouts fail explicitly.
- Images open in a contained gallery with previous/next and fullscreen controls.
  Videos use always-visible Marquee controls for play/pause, seeking, 10-second
  skips, mute/volume and fullscreen. They stay with the video in fullscreen
  rather than relying on platform-native overlays. Position is
  persisted periodically and on pause/close. Immediate reopen uses the latest
  position; closing before metadata loads cannot replace an existing resume point
  with zero. Starting video pauses Marquee's OST playback.
- Imported videos default to a **Contains spoilers** badge. The owner requested
  an advisory label instead of the initial reveal switch; titles and playback are
  accessible without an extra gate. Media details allow editing titles and spoiler
  labels. The MP4/WebM container check is not a codec guarantee: unsupported
  playback produces an explicit conversion message.
- Raw M2V cinematics are indexed but **Needs conversion** prevents importing them
  as playable clips. Automated conversion jobs, companion audio pairing,
  subtitles, generated video posters and video-specific metadata are still open.
  The one-off GoW3 conversion below is an acceptance pilot, not a shipped
  automatic converter.

Additive `game_media_*` tables store independent collection IDs, explicit game
links, opaque asset IDs, source attribution and resume state. Managed copies use
content hashes beneath `<data>/game-media/`. Removing an asset revokes its stream
lookup but keeps original files and retained managed copies; garbage collection
is separate work. HTTP access uses item-scoped capabilities, distinct from music
capabilities and the API bearer token, with byte ranges and HEAD support. Both
native and browser surfaces remain loopback-only; this does not close ML3/ML4.

### GoW3 disc acceptance — 2026-10-24

The owner's extracted BCUS98111 ISO contains **69 media candidates**, including
56 video entries; four are MP4 promotional clips. Their adjacent video metadata
identifies Gran Turismo 5, Heavy Rain, ModNation and MAG. These are disc extras,
not asserted GoW3 gameplay cinematics.

The isolated pilot imported three images and the selected 91,404,648-byte MAG
MP4. It is H.264/AAC, 1920×1080 and 76.777 seconds. A separate selected
68,005,304-byte `CRONOSDEATH.M2V` was prepared manually using installed NVIDIA
NVENC into a 26,555,330-byte H.264 MP4, 1280×720, 33 seconds. That preview is
explicitly **video only**; the separate game audio has not been paired. The source
ISO and archive remain intact, and no bulk cinematic extraction was performed.

Headless Chrome acceptance exercised actual video decoding/playback, spoiler
reveal, image loading, immediate resume at 24 seconds and a 390-pixel layout
without horizontal overflow. Native desktop audio,
fullscreen and interactive acceptance remain separate checks. Isolated logs,
codec probes and screenshots are kept under ignored
`data/manager-pilot/media-ui-pilot/`; no media payloads enter Git.

The main library now contains **God of War III — Disc extras** with two artwork
images, the correctly labelled MAG promo and the GoW3 video-only preview:
121,452,900 managed bytes in total. It is now linked to the verified GoW3 ISO game entry. Open Games → God of War III
→ Media, or use the independent Media destination. This does not make the PS3
title playable; its launch adapter remains pending.


## Product shape

Add a top-level **Music** destination with albums, artists, soundtracks and a
searchable track view. Game OST tabs open the same albums and playback queue;
albums also remain reachable when unlinked from a game. Keep games and music
visually related, with separate Play accents and explicit actions. Use album
artwork, consistent metadata, clear unavailable states and a persistent player.

A connection to an existing Jellyfin server is an optional provider, not a prerequisite for Marquee
hosting its library. Reuse the existing core and manager rather than building a
second catalogue or acquisition manager.

## Delivery and acceptance

| Priority | Work | Acceptance before expanding |
| --- | --- | --- |
| ML0 | Finish local music acceptance | Native app playback, seek, volume, pause on game launch, navigation and error behavior accepted on the actual desktop; keyboard and responsive layouts checked |
| ML1 | Global Music library and queue | All saved albums browsable independently of games; search/filter, queue inspection/reorder and play-next; album/game links survive edits and rescans |
| ML2 | Library folders, metadata and artwork | Reviewed folders and incremental rescans; bounded tag/art parsing, album/artist identity and explicit overrides; missing files preserved; artwork ownership/source retained |
| ML3 | Remote hosting foundation | Done 2026-12-24 on the computer's side: [other devices](#other-devices-in-the-home-network), [games](#games-on-a-tv-or-phone) included. More consoles and polish: ML9 |
| ML4 | Direct remote music client | Authenticated browse/search/artwork/queue and playback on a second device; seeking, offline/expired sessions and codec negotiation tested; credentials absent from logs and exported media URLs |
| ML5 | Session and output controls | Show where music plays; separate queues by playback session; explicit transfer/control of an authorized session, with pause/reconnect behavior tested and no accidental host playback |
| ML7 | Films and series | Done 2026-12-23: own folders, conversion, resume, Enhance, posters, descriptions, episode names, trailers, popular titles, audio tracks, subtitles (text, pictures, written by AI), sharing between your own devices. Next: correcting a wrong match; translated subtitles; sharing episodes and subtitle files |
| ML8 | One page per story | A game's page shows its trailer, soundtrack and the films or series based on it, and the film's page links back |
| ML9 | One app for TVs and phones: games, films, music, pictures (owner, 2026-12-23) | In progress in its own GPL-3.0 repository, `marquee-tv`, a fork of moonlight-android. One design of our own for both: tabs at the bottom on a phone, at the top with remote selection on a TV. Works in the Android emulator (2026-12-24): finding and pairing the computer, home, films, series, playing and seeking, music with a bar that stays, pictures, and games: Sonic 2 started on the phone with our own touch buttons, continued on the TV in the same level, and ended from there. Touch buttons follow the console and give way to a real controller. Since then every installed emulator can run on the private screen, NES and SNES games play with their own touch buttons (red B A, coloured diamond), and the emulator's menu bar no longer shows. SELECT and SNES X/Y, a GBC game, Xbox 360, PS1, PS2, PS3, N64 and GameCube followed on 2026-12-24, each with its console's buttons. **Films, compared with Jellyfin** (2026-12-24): wide pictures, title letters, episode pictures with their descriptions, and the next episode starting by itself are done; MKV files play directly (before, none did), a film whose picture or sound the device cannot decode is converted (tried with MS-MPEG4 and DTS); search on the device over films, actors, genres, episodes, games, music and pictures; "Recently added", and sorting, genres and "Not watched" in Films; our own player with small pictures while seeking, skipping recap and intro, the next episode offered when the credits begin, choice of sound and subtitles (also while converting), their size, colour and background, and waiting for a lost connection. **Games, last step** (2026-12-24): Dreamcast, PSP, DS, Saturn, Neo Geo, Wii U, Switch and the first Xbox, each with its own buttons; on DS, Wii U and Switch the finger is the pen; a menu over the game (X, Back, or START + SELECT + L1 + R1) with Continue, Change disc, Leave and End game; the waiting picture, Marquee's own reason when a game stops, and the picture settings in the app's design; 1080p instead of 720p; the computer's name when connecting. What is left, in order: [where to continue](ROADMAP.md#where-to-continue-2026-12-24). The emulators are the acceptance: no test on a real TV or phone is planned (owner, 2026-12-24). Speaking Jellyfin's protocol, for TVs without Android, stays the alternative: from its behaviour and public API, no GPL-2.0 code copied |
| ML6 | Optional providers and expansion | Jellyfin adapter, reviewed acquisition jobs and additional media types only after their own interoperability, format and resource limits pass |

Metadata and artwork improve recognition; they never gate local Play. Follow
[Jellyfin's music guidance](https://jellyfin.org/docs/general/server/media/music/)
on tags, album organization and artwork as a reference, while preserving manual
Marquee links rather than merging releases merely because their names match.

## Other devices in the home network

`devices.rs` lets the owner's TV or phone browse and play films, music, pictures and,
with `device_games.rs`, games.
It is off until **Settings → Local sharing → TV and phone** turns it on.

- **Encrypted.** TLS with a certificate made once on this computer
  (`<data>/devices/`). It is self-signed: the device keeps its SHA-256 and accepts
  no other. While pairing, both screens show its first eight characters.
- **Pairing.** Marquee shows a six-digit code, valid for three minutes, one device
  and five guesses. The device gets a random secret; Marquee stores only its hash.
- **Finding the computer.** A device sends `marquee?` by UDP to port 47830 and gets
  `{"app":"marquee","port":…}`, so nobody types an address on a TV.
- **Few rights.** A list of allowed commands (`ALLOWED`), not a list of forbidden ones.
  Folders and sources are left out of the answers. The computer's own token does not
  work here, and a device's token does not work on the computer's local address.
- **Removing** a device ends its secret and every address made from it.
- **Home network only.** Callers from public addresses are dropped; nothing opens a
  port on the router.

### Your other computers

`computers.rs`. Each computer keeps its own library; paired ones show each other's games
in **Games**, one entry per game, and a game's page says where it is. Set it up under
**Settings → Local sharing → Your computers**: *Show computer code* on one, *Enter
computer code* on the other. It uses the same service, port and certificate as a TV or phone.

- **Own table, own rights.** A computer may ask for `catalogue`, a cover and `unpair`,
  nothing else. A code for a TV does not let a computer in, and the other way round.
- **Both ways.** Each side stores a secret to call the other with (a private file in
  `<data>/devices/computers/`) and the hash of the one it is called with, and accepts only
  the certificate compared while pairing.
- **What is sent:** titles, facts, serials, file sizes, content hashes and covers. No
  paths, playtime, saves, firmware or keys.
- **Asked every 30 seconds.** The last list is kept, so a computer that is off still
  shows, as offline. After a change of address it is found again by its certificate.
- **Same game:** system and serial agree, or the SHA-256 of the file (read for files up to
  512 MB without a serial). A title is never enough; the owner can link and unlink copies
  on the game's page. Links stay on the computer where they were made.
- **Removing** a computer ends the pairing on both sides. One that is off finds out when it
  next asks. No game is deleted.

| Request | Answer |
| --- | --- |
| `POST /pair-computer` `{"code","id","name","os","token","address","fingerprint"}` | `{"id","name","os","token"}` |
| `POST /api/catalogue` `{"have","address"}` | `{"name","os","tag","games"}`; `games` is null when `have` is the current `tag` |
| `GET /cover/<game>` | the picture |
| `POST /api/unpair` | ends the pairing |

### Games on a TV or phone

The game runs on this computer's private screen
([headless streaming](HEADLESS_STREAMING.md)) and the device receives it as a
Moonlight stream, with the same settings and saves as local Play. Mega Drive, NES, SNES,
GB, GBC, PC Engine, N64, GameCube, Xbox 360, PS1, PS2 and PS3 games can be started; the others are in
the list to look at
([state per console](HEADLESS_STREAMING.md#consoles-on-a-tv-or-phone)).

- **No second pairing.** All paired devices share one certificate for the streaming
  host, handed over on the encrypted connection (`game_key`). Removing a device makes
  a new one.
- **A game moves between screens.** A device takes its turn only after the host
  accepts its launch. The previous viewer then leaves and the new one sees
  `ready` in `game_state`. A refused launch leaves the first viewer in place.
- **End game** requires the `session_id` from the state shown when the user chose
  to end the game. Send `{"session_id":"…"}` to `game_stop`. Reconnecting to the
  running game keeps its ID. Starting it again gets a new ID, even on the same
  host. Marquee rejects missing or stale IDs with `GAME_CHANGED`. Refresh the
  state before offering another confirmation. Update the server and device
  apps together to use this protocol.
- **Open ports.** While such a game runs, 47984, 47989 and 48010 (TCP) and 47999,
  48100 and 48200 (UDP) listen on the home network, for that certificate only.
- **Controllers.** A device's controller, or its touch buttons, becomes a virtual Xbox
  controller of this computer: the container gets `/dev/uinput`.
  Other programs here can see that controller too. Mouse, keyboard and touch stay
  inside the private screen; Wolf's test stream, which would make a mouse and keyboard
  for the whole computer, is left out of this host. Other joysticks are hidden from the
  game. Without write access to `/dev/uinput` only a keyboard works.

The device's requests, on port 47830 (or the next free one up to 47839):

| Request | Answer |
| --- | --- |
| `GET /hello` | `{"app":"marquee","version":…}` |
| `POST /pair` `{"code","name"}` | `{"id","token"}` |
| `POST /api/<command>` with `Authorization: Bearer <token>` | `films`, `film_tracks`, `film_marks`, `film_speech`, `films_position`, `films_watched`, `music_albums`, `media_collections`, `media_position`, `games`, `game_play`, `game_state`, `game_key`, `game_here`, `game_left`, `game_stop` |
| `POST /api/film_url`, `music_url`, `media_url`, `art_key` | an address or key for that item |
| `GET /film/…`, `/music/…`, `/media/…`, `/art/…` with `key=` | the bytes, with ranges. A film comes as its own file, whatever its format; `&start=` converts it, `&preview=<n>` is the sheet of small pictures from `n` × 600 seconds on. `/art/` also has `back-<id>`, `logo-<id>` and `still-<id>-<season>-<episode>`, where `<id>` is the title's `imdb` |

## Two ways to reach Marquee

**Direct media playback** sends catalogue data and authorized audio to a remote
client, which decodes it and owns its playback position, over the service above.
Do not expose the existing developer API bearer token as remote account access.
Keep authentication separate from short-lived, narrowly scoped media access,
and review cross-origin policy and proxy behavior before enabling clients.

**Stream Marquee** captures a launcher desktop and its audio for a Moonlight-like
receiver. Music must run inside that captured desktop/audio session. It is useful
for browsing and launching games remotely, but does not provide an independent
audio-only library client. Follow the existing
[streaming/audio hosting plan](STREAMING.md#launcher-music-and-media-streaming).
Never silently capture the user's unrelated host desktop audio.

Original imports, playable media and retained download/torrent payloads remain
separate. Acquisition follows the durable manager roadmap; playback should not
depend on retaining an archive or keeping a torrent active. This plan creates
no network listener, account or background download.

### Finite video framing and visible controls

The owner's desktop test found that the MAG promo showed a native “live
broadcast” label and no usable controls. Its large byte-range responses were
chunked without Content-Length: tiny_http changes transfer framing at 32 KiB
by default. Media serving now keeps the known lengths for full, HEAD and range
responses while streaming bounded file readers. Regression tests use payloads
and ranges above that threshold. This also applies to local OST streaming.

Fedora GStreamer acceptance now reports the MAG promo duration as 76.777 seconds,
seekable, and successfully seeks to 30 seconds. Marquee renders its own visible
control bar, with native video overlays disabled, so desktop WebKit does not
determine which controls are available. Browser acceptance passed play/pause, a 45-second seek, 10-second rewind,
volume changes, visible fullscreen controls and a 390-pixel layout without
overflow or script errors. The rebuilt native desktop is awaiting the owner’s
recheck. Evidence is recorded in the ignored pilot artifacts.

### Compact layout and advisory spoilers — 2026-10-25

Game details now use Overview / Media / Metadata, with Soundtrack / Images /
Videos inside Media. Global Media offers the same sections; Music remains a
direct shortcut to the album library. Pickers and disc candidates follow the
selected media type. Video captions no longer explain remembered position. Both
music and video controls are thinner; labelled device popovers use rectangular
hover surfaces. The sidebar toggle keeps its accessible name and tooltip without
a visible text label.

Owner acceptance on 2026-10-25: the updated GoW3 Media layout was confirmed
working in the rebuilt desktop. Automated game-page acceptance covered the
Soundtrack / Images / Videos sections, advisory badges without a reveal switch,
no playback-position footer, an icon-only sidebar toggle, reviewed search results
and a 390-pixel layout without overflow or script errors.
