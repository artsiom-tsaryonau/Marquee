# Typography and spacing review

Reviewed and implemented 2026-11-29. This extends the
[asset and UX pass](ASSET_UX_REVIEW.md) with measured typography/layout work.
Manrope remains the app font; the changes address inconsistent inheritance,
small text, alignment and editor placement.

| Finding | Before | Implemented result |
| --- | --- | --- |
| Media-editor input typography | Browser-default Arial at 13.33 px among Manrope labels | Form controls inherit the app family; text fields use a 15 px base size |
| Game-details alignment | At a 1920 px viewport, the upper information rail began about 98 px left of the installation rail | Both grids share a 320 px rail and 28 px gap; measured left-edge difference is now zero |
| Small facts/activity labels | 10 px activity labels and 12 px release facts | Activity/caption text uses a 12 px base; release facts use 14 px with explicit leading |
| Reading rhythm | Many elements inherited browser-normal line height | Explicit 1.5 base leading, 1.25 heading/control leading and 1.65 description leading |
| Media section margins | Global soundtrack content used a 1100 px maximum; media tabs/images used 1240 px | Shared 1240 px media width keeps section changes aligned |
| Page-title hierarchy | Library, Tools, Music, Media, Settings and Streaming used unrelated title sizes | Shared responsive 28–34 px page-title scale; game titles and Home hero retain their own hierarchy |
| Filter alignment | Search, selects and filter chips had different heights | The desktop filter row measures 40 px across all eight tested controls; existing larger Big Screen minimums remain |
| Fixed-height select text | Component vertical padding reduced usable text height | Shared zero block padding preserves the label within the fixed-height select |
| Narrow soundtrack layout | Large artwork and a minimum-width title column wrapped into separate rows | A 72 px image and flexible title column keep artwork beside wrapping album titles |
| Card captions/status | Tight two-line titles and small status/fallback labels | More title leading and caption spacing; readable status/fallback sizing |
| Add album discoverability | The editor appeared below the complete album grid | The editor now appears above the grid, focuses Album title, keeps errors nearby and returns focus to Add album on Cancel |

Shared type/spacing variables live in `apps/desktop/src/app.css`. Existing
16–48 px responsive horizontal gutters are retained. Vertical page spacing uses
a shared 24–32 px range. Rem-based small/body sizes respond to the base text size.
No new fonts or runtime font-provider requests were introduced.

## Validation

- Frontend checks: zero errors/warnings; the full frontend regression suite passed.
- Production Tauri build passed. The existing approximately 508 kB Vite chunk advisory remains.
- Chromium layout checks covered Library, Music, Media, Settings and Tools at 390, 768, 1280 and 1920 px with no page-level horizontal overflow. Horizontal game shelves remain intentionally scrollable.
- Checked dark/light themes, Classic/Aircloud styles, a 125% base-text setting and Big Screen at 1280×720.
- Measured aligned wide-screen details rails, aligned media tabs/content, 40 px filter controls and Manrope form inheritance.
- An integration check verified that Add album places its editor above the grid, focuses its title, keeps a simulated failed-save error next to the editor, and restores focus on Cancel. No album was saved during acceptance.
- Visually inspected the real rebuilt WebKitGTK standalone Home, game details, Music and album-editor screens on an isolated 1440×900 headless display. Screenshots confirm decoded artwork, caption spacing, larger facts and native field styling. Extended interaction remains browser-verified; these checks do not establish controller or audible-playback acceptance.

Private before/after screenshots are in the git-ignored
`data/typography-review-20261129/` directory. The standalone checks used an isolated
library and browser profile. No live library records were changed by this pass.

The audit is bounded to the main browsing/detail/media screens. A later pass can
review dense setup dialogs and the active music-player footer with real playback,
as well as scrolling/sticky-header behavior, without coupling those changes to
this typography refinement.
