# Marquee UX, metadata and audio audit — 30 November 2026

## Evidence and limits

Reviewed Home, Games, game details, Media, Tools, Streaming, Settings, shared
navigation and the music/provider implementation. Started the production web
app; its HTML and authenticated music API responded HTTP 200. Browser inspection
is unavailable because the browser access host is unavailable. Findings below
come from code, database counts and automated checks, not observed rendered
layout or a claim of native playback acceptance.

The inventory was read without changing the user's library. The local edition
store contains **118 entries**, **80 covers**, and **67 edition-detail records**.
Stored facts include release years for 42 entries, genres for 66, developers for
55, publishers for 52, player counts for 51 and descriptions for 51. These are
stored edition facts, not an assessment of correctness or all external store
metadata. There are 2 reviewed provider matches and no catalogue links.

Media contains **130 images**, **2 videos** and **18 soundtrack albums**. All
albums have source links; 15 have artist text. Only Sonic the Hedgehog 2 has
local audio: **24 tracks**. The other 17 albums are source references. There are
no explicitly stored album-cover overrides; the UI can still use linked game
covers. A source link alone does not establish that an album is playable.

## Screen and workflow findings

| Area | Finding / fix in this pass | Remaining acceptance or follow-up |
| --- | --- | --- |
| Home | Loading initially looked like an empty library with Add games placeholders. Show loading text before offering an empty-library workflow. | Check hero contrast with bright/dark art in both themes. |
| Games | Sticky filters used top:16px under the 52px app header. They now use the measured header height plus spacing. Loading counts no longer claim zero games. | Narrow layouts and platform-picker keyboard traversal. |
| Game details | Returning from Tools reset Overview/Media/Metadata. Remember the tab by game identity for the current session. | Verify long action rows and variant changes visually. |
| Media | Source-only music lacked a route to acquire playable audio. Add explicit track downloads with status/cancel and automatic library refresh; retain video source links. | Live external-source extraction and native/browser playback. |
| Tools | Existing search, My platforms, attention states and management menu are retained. | Real firmware and emulator Open/Configure workflows; scope relevance is platform-based, not per-game compatibility. |
| Streaming | Existing next-action overview and advanced diagnostics are retained. | Actual host/viewer pairing and controller acceptance. |
| Settings | Returning from Tools lost the category. Remember category and scroll in the client session. Sticky categories now clear the header and scroll within short windows. | Native folder pickers and provider failures. |
| Shared style | Settings headings used muted uppercase text unlike the other screens. Use the shared section-title scale and normal casing; wrapping segmented controls and bounded key inputs improve narrow layouts. | Render at narrow/wide sizes and increased text size. |
| Navigation | Add a keyboard Skip to content link and explicit collapsed-sidebar names. Big Screen navigation can wrap and its scrolling tab strip can shrink. | Screen-reader and controller traversal in the actual clients. |
| Build parity | The launcher checked freshness against only the desktop executable. A shared successful-build receipt checks all three artifacts and source freshness, so a native-only rebuild cannot leave browser commands stale. | Regression tests cover replaced/older artifacts and Cargo legitimately reusing an unchanged manager. |

Preferences and secrets are not added to navigation memory. Settings forms,
configuration drafts and media playback are not automatically restored.

## What can be collected

| Source | Useful data | Current behavior and next priority |
| --- | --- | --- |
| Game providers | Title, year, genre, developer, publisher, players, description, cover and screenshots | Existing reviewed matching and missing-field enrichment should fill gaps first; preserve explicit corrections and source attribution. Review the 38 missing covers and unmatched titles before bulk collection. |
| Catalogue/disc data | Serial/title identity, region, language, revision, disc/media identifiers | Existing metadata review and catalogue matching remain available; only offer exact matching for supported media. No catalogue records are currently linked in this inventory. |
| Local audio | Embedded title, duration, front-cover artwork; potentially album, artist, composer, track/disc number, date and genre | Duration/artwork already work. New imports now prefer a bounded, cleaned embedded track title over the filename. Existing imported titles remain untouched. Broader album/artist/tag mapping needs a review model to avoid replacing shared album edits. |
| yt-dlp source inspection | Video/playlist title, uploader, canonical URL, duration, playlist entries | Existing search/preview retains this information. The uploader identifies the account and must not be assumed to be the composer. Playlist previews are limited to 50 entries. |
| Explicit yt-dlp audio extraction | Local audio with available metadata and thumbnail embedded | Added selected-video downloads into an existing/linked album. MP3 output fits current imports and playback; converting compressed audio to FLAC would not recover lost quality. |
| Rich yt-dlp metadata | Chapters, descriptions, upload/release dates, artist/album/track tags when the extractor supplies them, thumbnail and an info-JSON sidecar | Useful follow-up: reviewed track provenance and chapter-based track splitting. The current UI does not model those fields. Sidecar export and chapter splitting are not implemented in this pass. |

The [official yt-dlp documentation](https://github.com/yt-dlp/yt-dlp#readme)
documents audio extraction, metadata/thumbnail embedding, JSON output and chapter
handling. Availability varies by extractor/source; the table lists capabilities,
not a guarantee that any particular video supplies authoritative music tags.

## Audio acquisition behavior

Videos collections also offer **Link video** for YouTube watch and youtu.be
addresses. Saved links are normalized, labeled **Watch on YouTube**, and open
externally; no video file is downloaded or routed through the local player.
Existing edit, spoiler and remove actions apply to the link. Local MP4/WebM
imports remain available. Link availability on YouTube is not verified.

In Music or a game's Soundtrack view, choose **Find audio / Find soundtrack**.
For video results, choose **Download audio**. For playlists, **Preview tracks**
then choose the individual track to download. **Link source** continues to record
the source without fetching media. Existing albums have Find audio beside Add
tracks, and local file import remains available.

One audio job runs on the Marquee computer at a time. A verified managed yt-dlp
helper and host ffmpeg produce MP3 with available tags and thumbnail. Progress,
completion, cancellation and source/dependency errors appear above the music
browser. Tabs can navigate away and revisit status while the process runs;
completed tracks use the ordinary local player. The job status is in memory,
not a restart-resumable download queue. Restart/recovery belongs in the shared
persistent Downloads subsystem before offering bulk unattended album acquisition.

Only an individual canonical YouTube video is accepted per job. Playlists are
not silently downloaded in full. The worker has a 15-minute limit, 512 MiB input
selection limit and 1 GiB working-output limit. Cancellation terminates its
process group, including conversion. Failed/cancelled staging is removed and
tracks publish only after conversion succeeds. Cancellation during the final
short import phase returns a finishing message rather than removing published
music. Existing album details/artwork and duplicate imported track titles are
preserved. Browser and standalone use the same backend start/status/cancel API.

The app stores only the fields its model supports; available tags/artwork remain
in the imported MP3. It does not assign an uploader as the album artist. Source
restrictions or missing ffmpeg can prevent extraction; source links remain useful
and local file import remains available. A whole-album video becomes one local
track; splitting by chapters is future work.

## Verification

### Metadata review follow-up

Refreshed the four uncovered console entries through the existing conservative
provider flow: Gran Turismo, Gran Turismo 4, Guilty Gear -Strive- and PRAGMATA.
This added four covers, six collection images and two edition-detail records;
all four reports had zero failures. The local store now has **84 covers**, **136
images** and **69 edition-detail records** across 118 entries. No console entries
remain without a stored cover. The 34 remaining cover gaps are Windows/Ren'Py
entries, including application launchers; they need local artwork or a reviewed
match rather than an automatic console-art guess.

Settings → Library maintenance → Artwork and detail coverage now offers
**Review missing** per field. It opens Games with a visible Missing details
filter and individual **Review metadata** actions opening the game's Metadata
tab, opening artwork search for covers and game-details search for other fields.
The queue follows ordinary search/platform filters, result counts and Clear
filters, and retains its state when returning from a game. Completing a
missing field removes that entry from the corresponding queue. Home platform
shortcuts, legacy native-port navigation and catalogue browsing reset this new
filter when changing scope. Coverage and review use the same presence rules;
unknown/blank text does not count as collected metadata. Catalogue discoveries
do not inflate personal-library coverage. Live layout acceptance remains pending.

Regression coverage includes shared client API routing, tab/category context,
bounded audio-tag parsing, preservation of existing titles, converted-file import,
duplicate import, cancellation, staging cleanup and invalid-source rejection.
Live Sonic 2 playlist inspection returned all 24 tracks. The production API also
successfully downloaded and imported **Title Theme - Sonic the Hedgehog 2 [OST]**
as one local audio track in an isolated temporary library. No audio was added to
the user's real library during this audit. Automated checks and native/web
production builds passed; rendered layout and native/browser playback acceptance
remain pending because the UI inspection surface is unavailable.
