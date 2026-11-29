# New games, assets and UX review

Reviewed 2026-11-29. This records a completed library enrichment and desktop UX
pass; game compatibility is still owned by the individual play-check records.

## Inventory and live results

The audit covered 102 library entries. Of these, 85 were imported after
2026-11-27 23:00 CET, including 44 Ren’Py editions and 11 Windows entries.
The Windows group includes launcher utilities; the count is not a claim that
every imported program is a distinct game. The private full inventory is saved
in `data/media-review-20261129/final-inventory.json` (git-ignored).

| Recent group | Entries | Examples |
| --- | ---: | --- |
| PlayStation 4 | 7 | Bloodborne, Stray, The Last Guardian, The Last of Us Remastered, The Order: 1886, Red Dead Redemption, The King of Fighters XV |
| PlayStation 3 | 6 | Killzone 2/3, Demon’s Souls, MotorStorm and Pacific Rift; separate MotorStorm installations remain separate |
| Xbox 360 | 5 | Dead or Alive 5, Crazy Taxi, Sonic Adventure, Space Channel 5 Part 2, SEGA Bass Fishing |
| Xbox | 2 | Forza Motorsport, Splinter Cell |
| Nintendo 64 / GameCube / Wii U | 3 | Ocarina of Time, Metroid Prime, Super Smash Bros. for Wii U |
| Switch | 2 | Breath of the Wild, Nightshade |
| PSP / Vita | 2 | Persona 3 Portable, MotorStorm RC |
| Neo Geo | 3 | The King of Fighters ’94, Metal Slug 5, Samurai Shodown V |
| Ren’Py / Windows | 55 | Local editions and installed applications; unresolved identities remain explicit |

| Asset / data | Before | After | Added |
| --- | ---: | ---: | ---: |
| Covers | 17 | 47 | 30 |
| Gallery assets | 50 | 102 | 52 |
| Album/source records | 2 | 18 | 16 |
| Game-info records | 29 | 57 | 28 |

All 47 console entries now have a cover. The 52 additional gallery assets comprise
46 provider images and six reviewed local logo icons linked to nine visual-novel
editions. Generic engine icons were excluded. The three Neo Geo display names
were corrected using the [FBNeo driver identities](https://github.com/finalburnneo/FBNeo/blob/master/src/burn/drv/neogeo/d_neogeo.cpp).
Existing scan names and game identities remain intact.

The soundtrack additions are reviewed source links for 15 games, including two
Sonic Adventure volumes. They contain no newly downloaded audio. The reusable
[reviewed source catalogue](../catalog/soundtrack-sources.json) distinguishes
composer selections, release metadata and full soundtrack pages. Examples include
[Stray’s official soundtrack](https://store.steampowered.com/app/2086160/),
[Bloodborne’s soundtrack](https://music.apple.com/us/album/bloodborne-original-soundtrack/983475731),
and [Killzone 2](https://music.apple.com/us/album/killzone-2-original-soundtrack-from-the-video-game/1783817126).
The Last Guardian link is explicitly the 2023 remaster of the album. The Order
link is a composer’s selection, and Dead or Alive 5 links release metadata.

## Implemented fixes by use case

| Use case | Issue found | Result |
| --- | --- | --- |
| Identify a newly imported installation | Vita, Ren’Py and Windows became Platform unknown; native games inherited Emulated labels | Platform mappings, icons, runner fallbacks and launch-method projections now retain the correct system; native/Windows game badges and Runner controls use appropriate wording |
| Fetch missing media | New console systems were excluded from enrichment; Images offered only manual collections | Added verified platform mappings and upstream image collections; Switch can use provider facts/images without a libretro collection; Images now offers Find images for the selected installation |
| Understand an OST link | An album with zero tracks resembled a playable soundtrack | Cards and album headers distinguish linked sources, missing audio and partially available tracks; source-only albums explain View source versus local playback |
| Recover unavailable audio | Artist text hid the File unavailable message | Missing-file status stays visible alongside artist information |
| Recover an initial load error | Failed collection/album loads could show misleading empty-library prompts | Errors have retry actions and do not also claim the library is empty |
| Import real local artwork | Two PNG-named game icons actually contained WebP bytes and failed decoding | Bounded content-based WebP decoding now normalizes gallery copies to PNG; source bytes are preserved and file pickers accept WebP |
| Read attribution | Raw provider identifiers appeared in primary descriptions | Main attribution uses readable provider names; detailed identifiers remain in metadata |

Automatic matching still requires the same game. Seventeen additional provider
references were explicitly reviewed; only missing selected fields were filled.
Regional release-year guesses were omitted. The final Breath of the Wild artwork
review selected the original game and excluded the multiplayer mod and Switch 2
edition. This is artwork identity, not proof of a regional packaging match.
Platform IDs were checked against [TheGamesDB’s platform list](https://thegamesdb.net/list_platforms.php);
image collection names against [libretro-thumbnails](https://github.com/libretro-thumbnails/libretro-thumbnails/blob/master/.gitmodules).

## Verification and preservation

- Frontend type/accessibility checks: zero errors and warnings; complete frontend regression suite passed.
- Targeted Rust artwork, facts and game-media tests passed, including WebP/misnamed-file normalization, deduplication and original-file preservation; core Clippy and formatting passed.
- Production Tauri desktop build and release CLI build passed. Vite retains its existing approximately 508 kB main-chunk advisory.
- Headless Chromium verified desktop at 1440×900 and narrow layouts at 390×844: decoded gallery images, source-only playback state, Vita/native labels, media-tab keyboard navigation, failed-load retry recovery and dark/light narrow layout without horizontal overflow or page errors.
- The real standalone WebKitGTK executable was also visually inspected at 1440×900 on a private headless display using an isolated library snapshot: Home covers, game details, decoded gallery thumbnails, Find images, source-only OST status, pointer tab navigation, visible keyboard focus and page scrolling. The private compositor ended before the extended native keyboard-tab check; browser keyboard-tab acceptance passed. Native screenshots are saved in the private review directory.
- The complete repository pre-push script passed with two Rust test threads and loopback access. The restricted sandbox initially blocked a dev-server test; it passed with the required loopback/process access.
- All 102 original edition IDs, 102 media IDs, 32 roots and 160 sessions were retained. Original cover records were identical; 16 pre-refresh cached covers had byte-comparison baselines and matched. All 50 original gallery records and files were preserved.
- A live pre-refresh database backup is under the runtime `metadata-refresh-backups/2026-11-29/before.db`. Private inventory, preservation results and screenshots are in the git-ignored review directory.

Browser and bounded standalone checks do not establish native controller behavior,
audible decoding or new gameplay compatibility. The desktop executable was rebuilt
and opened, but no games were launched as part of the UX acceptance checks.

## Remaining work

The 44 visual-novel editions and 11 Windows entries still lack cover art, though
nine visual-novel editions now have reviewed local logo media. Loose local assets
were inventoried; ambiguous titles, generic engine icons and unreviewed images
were not automatically attached. Several titles need a known developer/release
identity before a useful provider search. Imported launcher utilities need a
reviewed reclassification flow rather than automatic deletion. Repeated MyDorm
editions and MotorStorm installations remain separate until their ownership,
version and save boundaries are deliberately linked.

Some games still lack gallery screenshots or provider descriptions. One bulk
Persona 3 Portable screenshot fetch failed; a selected retry completed with no
new image. This remains an asset-coverage gap, not a launch failure. Source-only
soundtracks require local audio files for playback in Marquee. These gaps remain
visible instead of being filled with unrelated assets or fabricated metadata.
