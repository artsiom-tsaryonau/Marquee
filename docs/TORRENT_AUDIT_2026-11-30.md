# Torrent integration audit — 30 November 2026

## Scope and evidence

Reviewed the embedded librqbit adapter, manager execution/history, migration,
library publication, archive preparation, shared native/web API and transfer UI.
Ran isolated loopback tests; no user transfer was added, stopped or deleted.
The browser/native inspection host is unavailable, so this is a code and behavior
audit with automated network tests, not rendered UI or two-physical-device acceptance.

Marquee implements **direct LAN device transfers**, not public torrent discovery.
The app embeds librqbit 9.0.1; it does not require qBittorrent or another client.
The Cargo `disable-upload` feature exposes the dependency's runtime upload
control; it does not mean all sharing is compiled out. Local code sets the
runtime flag from the user's receive-only preference, and real seeding/receiving
tests pass. See the [upstream release notes](https://github.com/ikatson/rqbit/releases)
for the dependency's runtime upload option and feature-gating history.

## Existing strengths

- Background manager owns transfer engines and durable history independently of
  library.db. Closing the launcher does not cancel accepted transfers.
- Local-only peer allowlists apply to incoming and outgoing connections; DHT,
  tracker announcements, multicast discovery, UPnP and proxies remain disabled.
- Metadata review is offline and SHA-256-bound to the exact `.torrent`. Paths,
  symlinks, ownership and destination conflicts are checked.
- Payload verification and piece-boundary checks precede archive preparation.
  Download completion is separate from preparation and library registration.
- Pause, restart, source disappearance, receipt publication/retry and legacy
  migration already have backend regression coverage. Stop retains files and
  history rather than deleting user payloads.

## Findings fixed

| Finding | Change | Effect |
| --- | --- | --- |
| Sharing requests deduplicated durable entries but not in-progress hashing jobs | Reserve one share preparation per edition; replace a failed job on retry | Multiple clients/repeated clicks cannot create duplicate preparation rows or hash the same game simultaneously |
| Disabled transfer setting cleared the UI's saved history | Read saved status while disabled and keep history visible | Disabling networking no longer looks like losing the records; explicit manager stop can still report manager-offline |
| Concurrent status replies could overwrite newer controls/results | Ignore late older status replies; route badge refresh through the same status path | A stale poll cannot rewind the currently accepted UI snapshot |
| Pause/Resume/Stop could be submitted together | Per-hash action guard, disabled controls and persistent per-item error text | One control request at a time, with visible retry state |
| Share preparation errors disappeared behind an empty game-page action area | Show status, prepare errors, Retry sharing and Resume sharing | Failed preparation and stopped shares have recovery paths |
| Clipboard failure put the entire link in a transient toast | Shared link control with expandable selectable text and automatic manual-copy fallback | Copy links remain usable in runtimes where clipboard permission is unavailable |
| A failed new `.torrent` selection could leave the previous review on screen | Publish selected path and review token together; clear the old review before selecting again | A stale approval cannot appear to describe a different selected file |
| Completed local shares inflated the Downloads badge forever | Sharing/seeding completion is quiet; transfer/attention states still count | The badge reflects work or intervention rather than all retained shares |
| Unknown transfer states were labeled as successful sharing | Explicit sharing label and unknown-status fallback | An unfamiliar state cannot falsely claim completion |
| Completed transfers had no direct route toward preparation | Review game files moves to archive preparation | Downloaded archives have a visible next step |
| Connection mode and local listener were hidden | Show enabled/receive-only mode, local address and a sharing/settings shortcut | Direct-peer `.torrent` setup and speed/upload settings are easier to find |

The network policy, settings and payload ownership boundaries are unchanged.
The audit does not enable public peers or silently import a downloaded game.

## Remaining priorities

1. **Edit/reconnect saved peers.** A changed sender address can strand a receive
   job. The UI cannot update its durable peer list; adding the same info-hash again
   reports that it already exists. Add an explicit validated peer-update operation
   that preserves metadata, payload ownership, history and preparation receipts.
2. **Destination and free-space review.** The review shows the owned destination,
   but the UI cannot choose one or preflight disk space. Review an alternate host
   folder before starting, with ownership and resume rules preserved.
3. **Selective file download.** All files currently download. Any file selection
   must update completion, required neighboring piece verification, preparation
   eligibility and storage estimates together; a checkbox-only UI would be wrong.
4. **Bounded history and management.** Add search/status filters and archival of
   old records. Keep Remove history separate from Delete downloaded files, with
   source/preparation dependency checks before deleting payloads.
5. **Device-level acceptance.** Test two real devices across IPv4/IPv6, firewall
   failures, DHCP changes, a sleeping sender, throttling, interrupted large games
   and launcher/manager restart. Loopback tests do not establish this acceptance.
6. **Progress/connection diagnostics.** Separate metadata lookup, hashing,
   verifying and payload download more clearly; show last progress and peer
   endpoints/reasons on demand. Consolidate polling rather than adding parallel
   status timers as more panels become transfer-aware.
7. **Public torrent support, if desired, is a separate product decision.** It
   needs an explicit transport/discovery design and interoperability acceptance;
   the current options cannot turn LAN-only mode into a general internet client.

## Verification

The transport's LAN-policy and transfer suites pass: private/link-local/loopback
acceptance, public peer/listener rejection, exact-byte file/folder transfer,
missing-source behavior and selected-file/piece-boundary integrity. New manager
coverage tests share-job deduplication and failed retry replacement. Frontend
regressions cover disabled history, old response rejection, per-transfer action
races/errors, clipboard fallback, review replacement/disposal and completion badge
semantics. Full repository checks and matching desktop, CLI and manager
production builds passed. Live UI, controller traversal and real-device tests remain open.
