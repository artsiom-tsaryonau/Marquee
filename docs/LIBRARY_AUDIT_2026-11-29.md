# Library and surface audit — 29 November 2026

## Changes delivered

Home rows, platform shelves, related games and the Library grid now share one
fixed-width, fixed-height game slot. Artwork is centered inside it with its
original aspect ratio: square CD cases and landscape cartridge boxes are not
stretched into DVD boxes. Image decoding no longer changes shelf widths.
Captions reserve two title lines and one detail line.

Single-choice dropdowns retain their original select elements, labels, values
and Svelte bindings, with a shared HTML options popup instead of GTK/browser
native menus. The popup uses opaque theme colors, fits the viewport, scrolls,
handles disabled options and groups, and supports arrows, Home/End, type-ahead,
Escape, Tab, and click-away dismissal. The game runner picker uses this same
path. Multi-select and expanded list controls retain native behavior.

Artwork refresh now checks conventional bundled covers and Ren'Py/PS5 launcher
icons before online fallbacks, including when a previous online miss is cached.
It validates and copies images into Marquee's artwork cache, keeps existing
covers, and records local icons as `local-icon`. It does not treat gameplay
images as covers. PS5 now has the distinct TheGamesDB platform ID
[4980](https://thegamesdb.net/platform.php?id=4980), enabling release matching,
facts and provider images through the existing reviewed matching pipeline.

Settings → Library locations now shows live coverage for covers and six game
facts, plus where to review missing details. Both surfaces use the same UI,
commands, SQLite library, matching rules and cache; only IPC versus authenticated
HTTP and native file picking versus host-path entry differ.

## Library results

Counts refer to raw library editions, including disc/installation variants; UI
grouping can show fewer games. There are **114 editions**, not 117 as initially
reported during the audit.

Two refreshes added **33 artwork assets** (9 provider covers and 24 bundled
icons), updated game facts 10 times, and added **30 gallery images**. The first
refresh reported one failed request; the final refresh reported zero failures.
All 80 cached artwork paths exist.

| Field | Present | Missing |
| --- | ---: | ---: |
| Artwork | 80 | 34 |
| Genre | 54 | 60 |
| Release year | 37 | 77 |
| Developer | 49 | 65 |
| Publisher | 47 | 67 |
| Players | 47 | 67 |
| Description | 47 | 67 |

All **58 console entries** have artwork. Ren'Py has **22/45** entries with artwork;
Windows has **0/11**. Remaining artwork gaps are therefore 23 Ren'Py and 11
Windows entries. Some Windows entries are launcher/setup applications rather
than games; they were not removed or relabeled during this audit. Bundled icons
are useful artwork fallbacks, not retail box-cover replacements.

## Metadata worth adding next

- Fill the six existing fact fields through per-game Metadata review. Unknown
  provider results should remain missing rather than be inferred from filenames.
- Add local Ren'Py display title/version extraction from declarative configuration
  without executing game scripts. Some entries still use compact folder names.
- Classify imported Windows launchers/installers separately from games, and review
  duplicate installations/versions before grouping them.
- Extend the data model for exact release date, edition-specific languages and
  regions, age rating with authority, and cooperative/online player modes.
  Preserve field-level source and user corrections during refresh.
- Offer a reviewed custom cover picker for provider-unmatched games, plus an
  explicit artwork kind/source so bundled icons and retail covers are distinct
  in the UI. Current artwork source is stored, but the common tile does not
  expose that distinction.
- Project explicitly chosen gallery fanart into library hero backgrounds. Provider
  images currently remain in the Media gallery; this pass did not silently
  promote arbitrary screenshots to hero art.

## Verification and limits

- 333 Rust core tests passed outside the sandbox, including server, artwork,
  metadata review, media capability and cross-surface library behavior.
- 122 frontend tests passed, including popup edge placement, disabled-option keyboard
  movement and metadata coverage counting; Svelte check: zero errors/warnings.
- Production web assets and optimized standalone/CLI binaries rebuilt. Clippy
  passed for core and CLI with warnings denied.
- Existing native UI and authenticated HTTP adapters share `commands(call)` and
  `gamesFromSnapshot`; per-surface file URL handling remains intentional.
- The computer-use browser host was unavailable and no native computer surface
  was exposed. Live visual acceptance of GTK/WebKit and browser rendering,
  including dropdown pointer activation, theme changes, scrolling and modal
  focus, remains unverified. Compilation and transport tests are not visual QA.

## Screenshot follow-up: repeated dropdown arrows

The supplied light-theme Images screenshot showed a tiled arrow pattern in
“Link an existing collection”. MediaLibrary's scoped `background` shorthand
reset background repeat and position, while the higher-specificity light-theme
arrow image remained active. The earlier HTML popup change did not address
this closed-field CSS conflict.

Shared select styles now protect `no-repeat`, right-center positioning, a
16×16 arrow size and inline text padding against component field shorthands.
The fix applies to both native and web surfaces, including other media and
metadata forms with the same field styling. Live confirmation remains pending.

## Screenshot follow-up: light-theme Home colors

The Home screenshot showed dark text over a near-black hero backdrop. The cover
backdrop used the dark theme's brightness reduction regardless of theme, and the
shared atmosphere gradients also used dark color stops in light mode. Light
mode now uses pale atmosphere gradients, a low-opacity hero image without the
dark brightness filter, and solid readable title/logo text. Dark-mode styling
retains its existing palette. Both production surfaces share these styles.

To open the same library in a browser, choose **Settings → Local sharing → Open in browser**. The web server starts when needed, and authentication is supplied automatically. `./scripts/run.sh web` opens the browser version; `./scripts/run.sh both` opens both surfaces or reaches the existing desktop instance. No normal workflow requires copying a token. `--no-open` keeps an explicit headless/script mode. The API still requires its internal token and read-only media capabilities remain separate.
