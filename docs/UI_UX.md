# UI and UX implementation pass

Updated 2026-10-24. This is an implementation
record, not a replacement for [the roadmap](ROADMAP.md). Direct Steam, then
compatibility/Epic, then GOG remain the store milestones. Navigation is Home,
Games, Media (Music/Films/Pictures/Videos), Tools, Streaming and Settings. Downloads and archives is a
Games-library panel, not a top-level destination.

## The same words everywhere

Windows and Linux show the same pages. The Android app (`marquee-tv`) and the iPhone app
(`marquee-ios`) have their own text, so use these words in all of them:

| Thing | Word |
| --- | --- |
| A game, album or film without a picture | No cover |
| Artwork, screenshots and photos in Media | Pictures |
| Films: seen, and the button for it | Watched; Mark as watched / Mark as not watched |
| Shelf of new things | Recently added |
| Stopping a game, and the question before it | End game; Unsaved progress is lost. End it? |
| Marked games | Favourites |
| The code for a TV or phone | Show code |
| The code for another computer | Show computer code |
| Consoles | `display_name` in `catalog/systems` |

## Cross-tab audit — 2026-11-30

The [live-service, UX and media follow-up](UX_MEDIA_AUDIT_2026-11-30.md) records
the current library inventory, header/navigation/loading fixes, retained Settings
and game-detail context, and explicit soundtrack audio downloads. The local web
page and music API were checked; rendered browser/native acceptance is pending.

See the [cross-tab UX audit](UX_AUDIT_2026-11-30.md) for the screenshot findings,
implemented Tools improvements, source-backed principles, remaining priorities
and visual acceptance limits. Tools now uses progressively disclosed filters,
normalized platform facets, explicit results/reset controls and readable metadata.

## Streaming, Settings and navigation follow-up — 2026-11-30

Streaming now presents status and one contextual next action before advanced
runtime diagnostics. Settings separates folders/imports, emulator/firmware
defaults and library maintenance. Media/Tools queries, selections, filters, view
modes and scroll survive navigation in the current client session, with separate
media/game scopes. See the [audit follow-up](UX_AUDIT_2026-11-30.md#follow-up-implementation--30-november-2026)
for behavior, regression coverage and remaining visual acceptance.

## Emulator selection beside Play (2026-10-25)

Supported local emulated games have an Emulator dropdown immediately beside Play.
It lists compatible registered runners, remembers the per-game override, and lets
Platform default restore the configured default. The former GB/GBC-only sidebar
control is removed. Saving disables launch until the confirmed snapshot arrives;
failed confirmation offers a retry instead of launching a stale choice. Native
ports and catalogue-only or launch-pending entries do not show this control.

Validation: state tests cover selection/save races, failed confirmation/retry,
clearing overrides and the TurboGrafx alias. An isolated browser fixture verified
Mesen → mGBA → platform default, launch using the saved override, unavailable
options, equal 46 px control heights and no overflow at 390 px. This validates UI
routing, not new emulator gameplay compatibility. Full repository checks and the
production desktop build passed.

## Implemented

- Home excludes catalogue-only discoveries, groups explicitly linked game
  identities in shelves/counts, limits platform shortcuts to four, and keeps
  the desktop hero stable. Big Screen focus can still preview a game. Mouse
  hover no longer changes the main Play target.
- Games separates Your library from Catalogue discovery. Catalogue imports
  stay available in discovery. Filters, search, grouping and return position
  remain shared, with distinct catalogue/ownership language.
- Global Add games opens the Games system picker instead of assuming PS2.
  Existing folder imports remain the supported flow; this pass does not add
  store connections. A subsequent roadmap step adds the [archive importer](INTAKE.md).
- Cards show readable titles underneath, with quiet platform-mark/title fallbacks, including failed cover loads. Offline
  drives, missing files, missing emulators, missing firmware, wishlists,
  catalogue records and uninstalled entries keep distinct status text.
  Continue playing uses equal-height artwork with variable widths measured from
  the image, preserving portrait, square and landscape proportions. Main grids
  keep equal invisible slots with bottom-aligned, uncropped covers. Real artwork
  has no colored side panels or resting border/shadow; hover follows its bounds
  and keyboard/controller focus has a distinct outline. Shelf arrows and thin
  scrollbars expose scrolling.
- Game pages use a consistent title, separate release details, labeled primary
  actions and optional identification/metadata details. Portrait art becomes a
  soft background with a foreground cover at larger widths. Home confines its
  darker cover backdrop to the hero so it fades before the shelves. Title editing has
  visible Save/Cancel controls under Manage game. Favorites expose pressed
  state. Descriptions use their supplied source instead of a fixed credit.
- Recommendations require matching genre and a launchable installation,
  exclude the current canonical game, group duplicate identities, and are
  labeled More in this genre. Sharing an emulator/source is not similarity.
- Hardcoded ProtonDB and anti-cheat claims have been removed. Launch overlays
  name the selected emulator. Optional metadata/firmware verification still
  does not block a supported Play action.
- Tools retains platform-first filtering and shared cards, with secondary type,
  availability and attention filters plus a compact view. Emulator installation
  is labeled Installed, not Ready. Required firmware gaps are explained.
  Firmware filenames expand on demand instead of setting every card's height.
- Native port setup in Tools shows requirements, supported actions and installation details
  instead of a decorative feature banner. Missing-ROM/data actions open the
  existing folder fallback rather than reinstalling the engine. Requirement
  copy describes current behavior rather than future development jobs.
- Settings has Appearance, Games and controls, Library locations, Artwork/API
  keys and Device sharing categories. An optional persistent expanded sidebar,
  distinct Tools icon, current-page semantics and larger Big Screen controls
  improve navigation. DuckStation setup routes through Tools.
- Launcher, source, emulator and installer dialogs isolate background controls,
  contain Tab and spatial focus, consume Escape once and restore prior focus.
  Held controller directions repeat after a delay; A/B remain edge-triggered.
  The unimplemented controller Menu hint has been removed.
- Exact catalogue matching is offered only for available `ps1_iso`/`ps2_iso`
  media, matching the backend capability. Other formats can use manual linking
  through Catalogue discovery. Checksums remain optional and never gate Play.

## Shared Tools catalogue follow-up

Roadmap Tools priority 2 brings native ports into the same ToolCard grid as
managed PCSX2/other emulators and launchers. Platform filtering stays primary;
Native ports is an optional type filter. Search includes game and port names.
Configure opens a contained modal with requirements, installation/version,
engine-versus-data status, appropriate install/update/open/folder actions,
progress and visible retryable errors. The old PCSX2-specific Tools header
installer is removed in favor of shared catalogue actions. Ports discovery and
Library game entries are preserved. Shared action dispatch prevents missing-data
states from accidentally reinstalling an engine. No new data-validation or
verified gameplay capability is implied.

## Port readiness contract

The current Rust port service reports `ready` when the engine is installed.
It does not validate the required retail data. The desktop projection therefore
maps this to `installed`: **Installed · game files unchecked**, with **Open
port** as the action. An available engine update does not establish game-data
readiness either. Opening a port may enter its own setup window.

The UI's `ready` state remains available for explicitly ready entries (including
existing demo fixtures). Do not map real engine installation to Ready to play
until a port-specific data check is implemented and verified. Refresh status
refreshes installation/update information; it is not a content validator.

## Verification

Frontend `pnpm check`, `pnpm test` and `pnpm build` cover compilation,
availability/actions, exact-matcher capability, personal hero selection,
unchecked installed ports, modal isolation/restoration and held-direction
repeat alongside existing regressions. Targeted Rust `ports::` tests cover the
catalogue and installer preservation/integrity behavior.

The subsequent DuckStation profile step normalized the existing Rust formatting
differences and passed the full repository checks, including native compilation.

No browser/native UI surface was available for this pass. Builds and mocked DOM
regressions are not rendered-layout or native-gamepad acceptance. Still inspect:

- Desktop and Big Screen at 1280×720, 1920×1080 and wide desktop sizes; dark and
  light themes; reduced motion; long titles; narrow layouts and text scaling.
- Actual contrast, card/status wrapping, collapsed/expanded sidebar behavior,
  portrait-only heroes, empty scopes and large-library scrolling.
- Keyboard/controller focus through each dialog, cancellation, game launch and
  return; native Tauri input remains a separate acceptance gate.
- Real port engine setup/game-data readiness and emulator controller/save gates.

## Follow-up boundaries

Persistent Downloads/jobs, direct store connections, firmware/media acquisition,
port data discovery/extraction, save management and normalized identity/defaults
remain backend/workflow milestones. This pass does not simulate their completion.
Persisted scan history, richer recommendations and provider-specific metadata
editing are further improvements; missing files still use existing library
management rather than a new relocation wizard.

## Mixed artwork follow-up

Continue playing prefers dedicated landscape art when available, otherwise the
original cover. Image dimensions determine card proportions after loading; an
estimated platform case ratio reserves space before that. Exceptionally narrow
or wide images have bounded shelf widths and remain contained without cropping.
Captions reserve two title lines. Missing artwork shows a muted surface with
platform identity and a readable title instead of repeated geometric pictures.
The hero foreground poster also contains the full cover.

Svelte checks, frontend regression tests and production compilation validate the
change; rendered layout, image-load movement, hover/focus and native gamepad
acceptance at the sizes above still require a live UI surface.

## Library and Home follow-up (recorded 2026-10-21)

The former root UX checklist recorded these implemented refinements:

- Source dropdown and shared `.ui-select`; run-method filtering removed from the
  library while edition/run selection stays on the game page. Player mode uses
  single/multiplayer/co-op; co-op shares multiplayer until richer metadata exists.
- Grouped platform tags, catalogue source links in metadata, cover attribution,
  and “Not in library” discovery cards with no Play action.
- One Add games menu; labeled platform chips ordered by collection size; stores
  grouped as Other. Search/Installed/Favourites/Filters/Sort form the primary row,
  with secondary filters on demand and only applicable sorts shown.
- Search/filter/sort, loaded cards and scroll survive game-page Back navigation;
  incremental scrolling retains a load-more fallback; Esc clears search.
- Readable two-line titles, full title on hover, region in subtitles, removed
  duplicate generated-art titles and corrected zero-hour presentation.
- Compact Home hero/poster/backdrop, recent-play selection, overview/platform
  shortcuts, wishlist row and muted slate branding.

Games without files are documented in [the unified library](UNIFIED_LIBRARY.md#games-without-files).
**Still open:** a library-card preview dialog; the full game page remains current
behavior. This dated checklist does not close rendered/native/controller gates.

## Presentation goals still to validate or extend

The player utility row now centers Queue, Volume, Device and Options on one
baseline. Volume and device details use anchored disclosures; Queue is a bounded
popover with outside-click/Escape dismissal and focus return. The device panel
reports local output only and does not imply remote music-device support. The
desktop player uses tighter vertical spacing, with a two-row narrow layout.
The sidebar is flush to the window's left/top/bottom edges, and the page meets
its right edge. An explicit Expand/Collapse sidebar button toggles the saved
expanded state; sidebar width and content offset animate together without an
overlay. Hover and keyboard focus do not expand it. Reduced motion disables
these transitions; the narrow-screen bottom navigation stays compact.

OST content ends after its album list without the persistent unlink/storage
footnote or added bottom padding. The relevant unlink action has a tooltip.
Album images are contained in their frames, and Add tracks is a filled secondary
control. Installation information remains stable across tabs; raw library IDs
live in a Library identifiers disclosure inside Metadata. Activity labels place
their icons on the same label baseline, with aligned values underneath.

Ports no longer have a separate main navigation destination. Installed native
ports remain game entries with a **Native port** tag and a Games filter; Tools
keeps engine installation/configuration and uninstalled port discovery. Legacy
`ports` navigation resolves to the filtered Games library and clears conflicting
discovery filters. Game identity, setup requirements and installed status are
preserved; removing the screen does not install engines or add ownership.

Platform identity uses original, bundled vector hardware miniatures beside names
in library chips/shelf headings, Home shortcuts, game facts and Tools filters.
Common systems have distinct silhouettes/colors; less common platforms use a
hardware-family treatment with their readable name retained. These are Marquee
illustrations under the repository license, not official console logos or exact
hardware-revision photographs; no new third-party art or runtime fetch is used.
The shared component is `PlatformIcon.svelte`, with profiles in `platformIcons.ts`.
Missing-cover cards use the same console identity, decorative game initials and
an explicit No cover label. Platform shelves avoid repeating their heading on
every placeholder, while mixed rows retain the platform name. Real covers are
unchanged. Icons supplement text and remain hidden from assistive technology.

Game details now have **Overview**, **Media** and **Metadata** tabs with wrapping
Left/Right and Home/End keyboard navigation. Media groups Soundtrack, Images and
Videos; videos carry an advisory top-right spoiler badge instead of a reveal
switch. Metadata owns reviewed provider search, catalogue matching and
artwork refresh; the duplicate Your copy / Review metadata / Soundtracks shortcut
panel is removed. Installation and compact identification occupy the right rail
across tabs. Full library/canonical IDs are now in the Library identifiers
disclosure within Metadata, keeping the right rail stable.
Overview shows the real description and related playable games, falling back to
the same platform when genre data is absent. Missing descriptions remain explicit.
**Edit** sits at the top right for locally editable ROM entries and focuses the
title field. Emulator settings is a direct installation action; the redundant
Manage game dropdown is removed. Source, firmware and sharing controls remain
installation-specific.

The desktop sidebar now extends to the viewport bottom. The full-width music
footer overlays its lower edge, while internal bottom padding keeps navigation
accessible above playback; the page still reserves measured player height.
Narrow layouts keep their navigation above the footer. Game action buttons have
an explicit shared height, and ready launch labels use the same blue treatment
on both Home and game details. The earlier mixed big/default sizing is removed.

Game Play now uses a consistent solid blue with contrast-adjusted ink for dark
and light themes, independent of cover hue and the music accent. Home/game-page
action groups share a 46 px height (54 px in Big Screen), common text sizing and
horizontal padding; icon-only Favourite uses the same height as its width.
Aircloud's compact secondary-button rule respects this group height, avoiding
the previous 40/46/54 px mismatch. Setup/acquisition actions retain their own
meaning rather than being styled as ready-to-play controls.

The cover-layout pass uses **Platform shelves** as the saved library layout,
with **Grid** retained in the layout selector. Shelves group the existing chosen
play option's platform without changing canonical identities; sorting/filtering
still determines the order within each system. Each shelf initially renders 12
games, with Show more and View all controls. View all selects that platform and
uses the paginated grid. Search, catalogue and single-platform views remain flat.
Grouping is therefore by the displayed installation, not a new game identity or
an assertion that each console has only one packaging shape.

Home shelves preserve recent-play/recent-add order. All shelf images share a
height and use variable widths; the decoded image supplies its actual ratio,
without cropping, with bounded width reservation. Platform case ratios are only
defaults for loading/missing-art states; regional packaging varies. In a filtered
grid, the platform default also reserves a more suitable row height. Missing-art
cards no longer repeat the game title both inside and beneath the cover.

**Settings → Appearance → Visual style** now offers **Aircloud Color** (default)
and **Classic**. The workspace dashboard's `web/src/theme.js` and `dashboard.css`
informed the slate surfaces, thin borders, compact 8–14 px controls/panels and
blue/teal palette. Marquee keeps its existing readable sans font, brighter game
accents and independently saved music color. Dark/light and effects preferences
remain independent; this is a Marquee adaptation, not an Aircloud runtime package
dependency. Cover frames remain hover/focus treatments. Rendered acceptance at
desktop/narrow/Big Screen sizes remains open.

The owner-selected game-page layout now follows a Steam-style media/details
structure without commerce or reviews: compact title, a large real-media stage
with selectable thumbnails, release information alongside it, then Play/manage
controls with local activity. Overview and OST remain below. The shared page
width aligns these sections; narrow windows stack the media and summary.
Cover-only games retain the cover's proportions in the stage. Missing images
show a labelled decorative placeholder; screenshots/trailers are not invented.
Installation/source details remain secondary. Gallery controls and native
desktop layout still require rendered keyboard/responsive acceptance.

The artwork/details pass adds a playtime/last-played/runner strip and a larger
cover alongside the game hero at desktop widths. Missing descriptions use an
honest library summary with artwork/metadata/music actions rather than leaving
technical matching as the main content. The later organization pass puts full
matching in Metadata and compact identification in the right rail. Find artwork
is available for ROM entries without disc serials;
Genesis now participates in the existing hash-based libretro cover lookup.
An unchecked firmware label is suppressed for systems without that requirement.
Music artwork distinguishes embedded/local album images from linked-game covers.

The 2026-10-24 music shell pass uses a full-width player footer and measured
height rather than unrelated fixed offsets. The desktop rail now continues
behind that footer, with internal padding keeping navigation accessible.
Desktop navigation includes Music; Add games stays in the Games library header,
and Big Screen moves to the top-right toolbar. Narrow navigation sits above the
player. Music albums and the session queue share the OST playback state. Visual
checks at narrow/wide sizes and desktop input acceptance remain open.

Home shelves must use real library/play/readiness metadata. Canonical pages retain
edition/run selection, separate saves and provenance-labeled screenshots. Keep
source/platform/runtime/install filters distinct and paginate or virtualize large
libraries. Manager Downloads must display measured progress or an explicit handoff.
Dark/light tokens, reduced motion, restrained effects, idle animation pause and
clear focus remain shared Desktop/Big Screen goals; Big Screen needs larger
targets, controller glyphs and reliable Back/context behavior. Native Tauri input
must be verified independently of browser Gamepad API tests. Capture supported
sizes/themes/input modes; a build is not visual acceptance. Optional collections,
notes, save backup, Gamescope and streaming remain [expansion work](EXPANSION_CATALOGUE.md).

The expanded sidebar toggle is icon-only, retaining its accessible label and
tooltip. Music/video control bars use less height; the labelled This device
control has a rectangular hover surface. The video viewer omits the remembered
playback-position explanatory footer.

### Reviewed game-details search (2026-10-25)

Games → Metadata → Search metadata and artwork now separates **Game details**
(TheGamesDB) from **Artwork** (SteamGridDB). Details are scoped to the game's
platform, including PS3, and show release year, genres, player count and an
expandable description preview. The owner chooses a specific release; results
are never applied automatically. The existing Settings keys are reused.

**Fill missing details** retains existing facts, game title, platform, artwork,
files and installations. The saved facts include provider/title-ID provenance.
Search reviews expire after 30 minutes, bind candidates to the game and platform,
and cannot be used across the artwork/details apply endpoints. Provider errors
never expose TheGamesDB's query-string key. This is not a region/serial exact
match, and developer/publisher enrichment is still future work.

Validation: full checks and real isolated-library search/apply passed. The PS3
God of War III search returned 19 platform-scoped candidates; selecting ID 843
filled year 2010, genres, player count and an 818-character description while
preserving title/platform/artwork. Browser interaction showed the preview and
provider picker correctly at desktop and 390 px, without overflow or JS errors.
No main-library metadata was changed by this validation.

Provider reference: [TheGamesDB API](https://api.thegamesdb.net/).


Collapsed-sidebar sizing now uses one explicit shell width variable for the rail
and content offset, rather than a relational `:has()` selector. Hidden labels
leave layout completely, icon buttons center in the collapsed rail, and the
sticky toolbar explicitly fills the content column. Expansion still moves the
content; mobile navigation and Big Screen retain their independent layout.


Tools → App lists now offers an offline Quiver-format discovery importer with
source naming, file selection, candidate selection, original-field/requirements
review and explicit import. Imported entries remain discovery metadata; recipe
mappings name existing Marquee adapters, while new/manual/unsupported entries
clearly require further work. Re-import reports Already present rather than
adding duplicate games. No new sidebar destination or launch button is added.


Games → Discover games now separates **Native games & ports** from imported
**Game references**. Native discovery shows the shipped engines, platform icons,
requirements, saved-project and install/job state. Saving a project does not
install it; Review & install opens the common port dialog, now mounted globally.
Unknown imported projects remain visibly unsupported for installation. Online
provider browsing and subscriptions remain future work.

## Home artwork, Controls and dropdown follow-up — 2026-11-30

Home now uses featured backgrounds/screenshots already stored in each game's
image collections, falling back to its cover. A larger banner reserves a readable
text surface in both themes. The main game gallery also includes those images,
preserves explicit image selection and falls back across image failures. Covers
keep their natural proportions without the large gray landscape frame. Genre
lists render as individual tags in Home and game details.

The former Keyboard block is now **Controls**: a code-native keyboard diagram,
controller face symbols, grouped bindings and an optional mapping preview.
Hover/focus highlights the actual mapped keys. Unavailable controls stay explicit;
the diagram does not send game input or invent bindings. Reduced motion disables
animated previews.

Dropdowns measure rendered option height, including wrapped emulator names, and
scroll the menu instead of the page to expose the active option. Supported
runtimes use the popover top layer to escape transformed/clipped dialog surfaces,
while retaining original select bindings and modal focus containment. Other
runtimes retain the HTML popup fallback. Live native/browser visual acceptance
is pending because the browser access host remains unavailable.
