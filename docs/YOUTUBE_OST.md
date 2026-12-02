# YouTube OST experiment and companion integration

Updated 2026-12-02. In-app cookie-free soundtrack discovery, explicit selected-video audio downloads and the [local soundtrack player](SOUNDTRACKS.md) are implemented. Durable bulk acquisition and a browser companion music handoff remain future work.

## Source and tooling

The owner selected [Sonic the Hedgehog 2 OST](https://www.youtube.com/playlist?list=PLvNp0Boas721Im_ZBhvDEuCqzLsRvlKb3),
uploaded by DeoxysPrime: 24 entries, approximately 43 minutes 33 seconds in the
playlist metadata. The watch URL's `list` parameter identifies the full playlist;
the initial `v` parameter identifies its first track. The uploader is not assumed
to be the composer or official release publisher.

The pilot uses the official Linux x86-64 standalone **yt-dlp 2026.10.21**, verified
against the release's `SHA2-256SUMS` and asset digest before execution:
`d8bd33fca9d5b23bd5b9952b3fca36db5c46331933fda9f598a3da14ce2c243f`.
It is stored privately under ignored `data/music-pilot/youtube/tools`, without a
system install. Existing Node 24 supplies the JS runtime, and existing FFmpeg
converts audio to MP3. The standalone includes the matching EJS solver; no remote
components or external plugins are enabled.

Playlist inspection and the initial title-track download succeeded **without
cookies or browser-profile access**. This source does not currently need the
browser extension to lend its authenticated session. Downloading public media
without cookies is the preferred first attempt; cookies are not a universal
requirement or a guarantee of success.

## Acquisition recipe and evidence

The foreground experiment explicitly sets `--ignore-config`, `--no-cookies`,
`--no-cache-dir`, `--no-js-runtimes` plus the selected Node path,
`--no-plugin-dirs` and `--no-remote-components`. It uses bounded connection/retry
settings, a 50 MiB input-file limit, a 3 MiB/s rate limit, fixed index/video-ID
output names and a private download archive. It first tested the 12-second title
track, then requested entries 1–24. There is no automatic sign-in, CAPTCHA action,
cookie extraction, proxy change or browser launch.

Audio-only source files are retained with `--keep-video` (the yt-dlp flag name
also applies to the original audio container). MP3 derivatives are prepared with
readable ordered filenames. Conversion does not improve source fidelity. Each
track is checked against its expected video ID, decoded completely with FFmpeg,
probed for audio/duration and hashed. Local hashes and decoding are transport/
structure evidence, not an official soundtrack checksum or rights attestation.

Private metadata, raw media, derivatives, resume history and receipts live under
`data/music-pilot/youtube`; they must not be committed. Raw extractor metadata can
include transient media URLs and should not be exported as a public report.
Do not delete or overwrite these sources when attaching copied audio to Marquee.
The existing OST importer owns album/track registration and copies playable audio
into the library's music storage, independently of game scanning.

All 24 tracks downloaded without cookies. Complete MP3 decoding, expected video
IDs, duration checks and hashes passed: 62,495,502 bytes of prepared MP3 audio,
approximately 43 minutes 22 seconds of probed audio. The original audio containers
were retained. The owner explicitly chose attachment to the main Sonic 2 entry.
After a private database backup, Marquee's normal library lease and authenticated
OST API registered one album with all 24 tracks available, in playlist order.
First/last track media responses matched their prepared hashes, and the game
edition records were unchanged. The temporary import server stopped afterward.
This proves acquisition, local decode and library/media handoff, not audible
playback in the native WebKit player; that remains a separate listening check.

## Extension integration: URL first

The current FMHY companion uses `activeTab`, scripting, native messaging and
Chrome download tracking for Vimm/Axekin. It has no `cookies` permission and its
typed provider protocol does not accept YouTube as a game provider. Do not feed
a playlist into Vimm's numeric game ID or treat audio as a console archive.

The next integration should be:

1. A user-invoked **Send soundtrack to Marquee** action reads only the selected
   YouTube tab URL. Validate HTTPS, exact allowed host/path, playlist/video IDs,
   duplicate query parameters, length and credentials; normalize the URL and
   discard irrelevant tracking parameters.
2. The paired native bridge forwards a typed music-source request to the hidden
   manager. It never accepts arbitrary shell flags or an unrestricted executable.
   This can reuse the existing paired channel, not the game-provider job shape.
3. The manager's pinned helper inspects metadata without cookies. Marquee shows
   playlist title/uploader, ordered track selection, duration and size estimates
   (clearly estimates), destination, output format and target game/album.
4. Approval binds the chosen source/video IDs and helper version. Durable jobs
   support progress, cancel, interruption/retry, duplicate prevention and verified
   audio preparation. Closing the launcher must not silently terminate accepted
   work. Per-track failures remain visible; partial success is not a complete album.
5. Publish a receipt to the OST importer containing provenance, ordered tracks,
   original/derived file hashes and the explicit game/album link. Keep source
   retention separate from player copies and preserve manual album metadata.

No additional browser permission is needed for the URL-only handoff. The browser
does not need to perform the media download; the manager should own yt-dlp.
Already downloaded MP3s work through **OST → Choose local files** today.

## Optional authenticated fallback

Only add a cookie handoff if an observed source requires it and the user chooses
that route. Prefer a fresh explicit grant for the selected YouTube session over
silently reading an entire Chrome/Firefox profile with `--cookies-from-browser`.
That CLI option can read more browser cookies than the selected site needs.

An extension fallback needs optional `cookies` and narrowly scoped YouTube host
permissions, requested during the user's action. Export only relevant cookies
through the paired native channel to a private temporary Netscape-format jar.
Do not put values in URLs, arguments, logs, job databases, extension storage,
receipts or exports. Use an opaque short-lived secret reference; remove the jar
on success, cancellation or expiry, and require renewed authorization to resume
an expired authenticated job. Do not broaden to all sites or Google account
cookies implicitly. Site restrictions may still prevent downloading.

The current companion's permissions and live registration are unchanged. The
cookie fallback, typed music manager jobs and popup handoff are still planned;
this successful public-playlist experiment does not establish those capabilities.

Primary references: [official release](https://github.com/yt-dlp/yt-dlp/releases/tag/2026.10.21),
[EJS/runtime setup](https://github.com/yt-dlp/yt-dlp/wiki/EJS),
[cookie handling FAQ](https://github.com/yt-dlp/yt-dlp/wiki/FAQ#how-do-i-pass-cookies-to-yt-dlp),
[Chrome cookie API permissions](https://developer.chrome.com/docs/extensions/reference/api/cookies).


## In-app source discovery (implemented 2026-10-25)

Game → Media → Soundtrack → **Find soundtrack** offers playlist and video
search, an ordered playlist preview and **Link source**. A browser YouTube search
link remains available. Opening a result is explicit; it never launches a browser
automatically to solve sign-in or verification challenges. No Quiver code is used:
Quiver’s separate app-list discovery integration does not provide soundtrack search.

The first search installs the same pinned official Linux x86-64 yt-dlp release and
SHA-256 recorded above under `<data>/music-tools/yt-dlp/2026.10.21/yt-dlp`.
Downloads have a 64 MiB limit and are published only after checksum verification;
the executable is rechecked before each operation. Other host platforms use the
browser fallback for now. This foreground metadata helper is not a durable media
transport. Installation can take up to 180 seconds; extraction is bounded to 45
seconds, 2 MiB JSON and 64 KiB discarded diagnostics. One discovery operation may
run at a time. Ephemeral metadata/diagnostics use temporary files that are closed
and removed afterward; raw extractor output is not persisted or sent to the UI.

Search uses flat, skip-download extraction with no user configuration, cookies,
cache, JS runtimes, plugins or remote components. It returns at most eight sources;
playlist inspection reads at most 51 entries and displays 50 with an explicit
truncation label. Requests accept canonical YouTube source IDs, never arbitrary
helper flags/commands or extractor URLs. Output exposes only bounded title,
uploader, canonical source URL and optional duration. Uploader is labelled as an
account, not treated as a composer. Results do not prove availability, completeness
or a matching game release.

**Link source** reuses an album with that canonical URL, adds the explicit game
link and preserves existing album title/composer/tracks. A new source album has
no playable tracks; use local audio import today. Linking cannot start an audio
download or make a remote video appear as local media. Repeat linking does not
create duplicate albums. Existing browser companion permissions are unchanged.

Validation: full checks pass, including canonical URL/ID constraints, helper
checksum/symlink rejection, bounded output/process cleanup, and duplicate-safe
source linking that preserves manually edited album metadata. A fresh helper
installation, real God of War III playlist/video searches, SonySoundtracksVEVO's
22-entry playlist preview and source link all passed in an isolated library.
Browser interaction passed search/preview/link at desktop and 390 px with no
horizontal overflow or JS errors. No audio or main-library album was downloaded
or changed by these tests.

Primary references: [yt-dlp search extractors](https://github.com/yt-dlp/yt-dlp/blob/master/supportedsites.md),
[playlist-filtered search](https://github.com/yt-dlp/yt-dlp/issues/1213).


## Additional library enrichment (2026-10-25)

The main God of War III entry now links the 22-track **God of War III (Original
Soundtrack)** playlist returned under SonySoundtracksVEVO. Full playlist inspection
completed without cookies and without truncation. This is a source-only album:
no new audio was downloaded or imported, and no local-playback claim is made.
Vanquish and original Splinter Cell playlist candidates were also found, but are
not linked to fabricated game entries; their archives still await game adapters.
Search results included a Vanquish film score and later Splinter Cell games, so
name-only first-result selection would have attached the wrong soundtrack.

Reviewed TheGamesDB original-release matches filled missing descriptions, genres,
years and player counts for God of War III (843), PS2 Vice City (4166) and both
PS1 Metal Gear Solid discs (196). Regional duplicates were inspected explicitly.
Edition IDs, user titles, playtime and runner overrides were checked unchanged;
existing covers were retained. Private provider responses and inspection receipts
remain ignored local artifacts, rather than copied into repository documentation.

## Reviewed library additions — 2 December 2026

The owner approved a bounded pass of 19 missing fact fields, three soundtrack
entries, six YouTube video links and three selected audio downloads. Changes used
Marquee's authenticated API after a private SQLite backup. Existing metadata was
not overwritten; identities, regional labels, titles, covers, runner choices,
favourites, play counts/time and history were retained for all 119 editions.

| Game / system | Missing facts added | Reviewed TheGamesDB record |
| --- | --- | --- |
| Demon's Souls / PS5 | Year, genre, developer, publisher, description | 73521; the 2020 Bluepoint remake, not the PS3 original |
| Gran Turismo / PS1 PAL | Genre, developer, publisher, description | 37021; its inconsistent regional year was omitted |
| Gran Turismo 4 / PS2 PAL | Year, genre, developer, publisher, description | 113325; original game, excluding Prologue, Platinum and Spec II |
| Gran Turismo Sport / PS4 | Year, genre, developer, publisher, description | 110765; standard title, excluding Spec II and special packaging |

Player-count fields were left unchanged because provider interpretations vary.
Source records describe release information; they do not establish current
online-service availability or game compatibility.

New soundtrack entries:

- **Demon's Souls (2020 Original Soundtrack)** — SIE Sound Team;
  [reviewed release page](https://music.apple.com/us/album/demons-souls-original-soundtrack/1539556482).
  Associated only with PS5. Source link only, with no downloaded tracks.
- **TMNT: Shredder's Revenge — selected soundtrack tracks** — Tee Lopes;
  [official soundtrack release](https://store.steampowered.com/app/2448070/).
  Added **King of the Spill** and **Clash of the Outcasts** from Kid Katana
  Records' official soundtrack uploads. Two selections, not a complete album.
- **Smell of the Game — official music video (short version)** — Daisuke
  Ishiwatari; one audio track from Arc System Works' short music video. This is
  explicitly not the full-length album recording or full Strive soundtrack.

Six source links now appear in game Media → Videos, under **Official videos**:

| Game | Source | Verified uploader |
| --- | --- | --- |
| Demon's Souls / PS5 | [Launch trailer](https://www.youtube.com/watch?v=qjZIw0VUezU) | PlayStation |
| PRAGMATA / PS5 | [Launch trailer](https://www.youtube.com/watch?v=ePFf7FCVTyQ) | Official Capcom Europe |
| Guilty Gear -Strive- / PS5 | [Smell of the Game, short MV](https://www.youtube.com/watch?v=2nmR_MUeATU) | arcsystemworks |
| Guilty Gear -Strive- / PS5 | [Ultimate Edition digital soundtrack preview](https://www.youtube.com/watch?v=duTiTFJ8N18) | arcsystemworks |
| TMNT: Shredder's Revenge / PS5 | [King of the Spill](https://www.youtube.com/watch?v=Yn0FuXCE6X4) | Kid Katana Records |
| TMNT: Shredder's Revenge / PS5 | [Clash of the Outcasts](https://www.youtube.com/watch?v=FhS_OxLvSIM) | Kid Katana Records |

The existing managed yt-dlp helper matched the pinned SHA-256 above. Inspection
and the three one-video audio jobs used no cookies, browser-profile access or
remote components. Marquee converted the selected audio to MP3, imported it and
recovered embedded artwork. Its foreground downloader cleans temporary staging;
it does not retain the original compressed source containers as the older Sonic
operator pilot did.

All three MP3s passed complete FFmpeg and GStreamer decoding to a silent sink.
Their total size is 10,229,607 bytes, with approximately 6 minutes 57 seconds of
probed audio. The library now has 21 albums and 27 available local tracks.
All 24 pre-existing Sonic track rows and their content-addressed SHA-256 hashes
remain unchanged. Existing album/collection records were also identical.
Browser verification confirmed the new soundtrack availability and the attached
external trailer control. No game or audio was played audibly during verification.

### Wayland behavior

Wayland does not prevent attached video links or local media. Marquee's native
client opens linked YouTube videos externally; it does not embed YouTube in its
local video player. Local video/audio decoding uses the host's WebKitGTK /
GStreamer stack ([WebKit documentation](https://docs.webkit.org/Ports/WebKitGTK%20and%20WPE%20WebKit/Multimedia.html)).
The reviewed host has OpenH264, AAC, MP3, Opus and VP9 decoders installed; the new
MP3s decode successfully through GStreamer. This is not a live native WebKit
playback, audible-output or fullscreen acceptance claim. The previous Wayland
visual/controller acceptance gates remain open.

Private records are retained under ignored `data/metadata-enrichment-20261202/`.
The pre-change database backup is under the runtime
`metadata-enrichment-backups/2026-12-02/before.db`. These private receipts and raw
extractor metadata are not public assets and must not be committed.
