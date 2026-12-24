# iPhone app: build roadmap

Written 2026-12-24 for a coding agent that has this repository, the owner's Mac, and no
other context. Read all of it before the first edit.

## 1. Goal

**Marquee for iPhone**: the counterpart of the owner's Android app
[marquee-tv](https://github.com/artsiom-tsaryonau/marquee-tv). It connects to a Marquee
server that already runs on a Linux computer in the same home network. On the phone the
owner browses and plays films, series, music and pictures, and plays the server's games as
a stream with touch buttons or a controller.

**It must work the same as the Android app**: the same pages, order, words, colours, player
controls and touch layouts. The Android app is the specification. When this file is silent,
do what it does. Differ only where iOS forces it (finding the server, permissions, the back
gesture), and list each difference in the app's `README.md`. Its code
is about 2,900 lines of Kotlin in `app/src/main/java/com/marquee/tv`.

**Not in scope:** changes to the server (none are needed), a Mac or Apple TV app, access
from outside the home network, editing the library, the App Store.

### Definition of done

1. The app builds on this Mac and runs in the iPhone simulator. It is a generic app for any
   iPhone with iOS 18 or later; **no particular phone is needed to develop it**.
2. It pairs once with a six-digit code and reconnects by itself afterwards.
3. A film, an MKV included, plays, seeks, and resumes where another device left it.
4. Music plays on with the screen locked; pictures open full size.
5. A game starts from the phone, takes touch and a controller, and can be left, continued
   and ended.
6. Every failure in section 9 shows a sentence the owner can act on.

What the simulator cannot show (real decoding speed, touch with several fingers, a locked
screen) is recorded as "not tested on a phone". It does not hold up a milestone.

## 2. Rules for the agent

- Work milestone by milestone, in order. Do not start one until the previous one's
  **Accept** list passes. Record results in section 11 of this file.
- Never claim something works that was only compiled. Say what was run, and whether it ran
  in the simulator or on the phone.
- The app is a new repository beside this one: `~/Projects/marquee-ios`. In this repository
  change only section 11 of this file.
- The app contains Moonlight's code, which is GPL-3.0, so the whole app is GPL-3.0: add the
  licence text and keep the copyright notices. Never copy its code into this MIT repository.
- Do not commit, push, create a GitHub repository or install system-wide software without
  the owner's OK.
- Never log or print: the device token, any `key=` value, the stream private key. Moonlight
  logs a lot: read what it prints about requests before keeping it.
- Short plain English comments that say why. No force unwrap (`!`) on network data.
- **Stop and ask the owner** at the points marked **ASK**.

## 3. What is known, and how

Checked on 2026-12-24 on the owner's Mac: MacBook Pro 2018 (MacBookPro15,3, Intel), 32 GB,
macOS 15.7.9, Command Line Tools with Swift 6.2.4, no Xcode yet.

| Fact | Evidence |
| --- | --- |
| **Xcode 26.3 is the newest that runs here** | 26.3 needs macOS 15.6 and has a Universal build; 26.4 and later need macOS 26.2, and 27 is for Apple Silicon only. This Mac is not expected to run macOS 26 |
| The server answers this Mac | UDP and `GET /hello` on the owner's server both answered |
| The protocol of section 5 works | A throwaway server was paired with and its read commands were called |
| No server change is needed for games | Apple's `SecPKCS12Import` took the server's ECDSA P-384 key and `URLSession` presented it to a test server. **Run on macOS, not iOS** |
| `CryptoKit` reads the key as `P384.Signing.PrivateKey(derRepresentation:)` | Run on macOS. `P256` fails: the key is P-384 |
| Moonlight's own key code takes RSA only | `createSecKeyFromPem` and `pemFromSecKey` in `CryptoManager.m`. Section 7 replaces that file |
| Moonlight at the commit below does not compile with Xcode 26.3 as it is | It uses iOS 27 classes such as `UIHingeInteraction`. `@available` does not help when the SDK lacks the class. Section 7 lists the places |
| Its libraries fit the phone and an Intel simulator | `lipo`: `arm64`, and `x86_64 arm64` for the simulator |
| MPVKit 1.1.1's `Libmpv` fits both too, and has `stream_cb.h` | Downloaded and inspected |
| **MPVKit and Moonlight clash** | Both bring FFmpeg and OpenSSL as static libraries. Section 4 separates them |

**Not tested:** everything that needs Xcode. No line of an iOS app has been compiled, and
no film or game has reached an iPhone.

The app needs iOS 18, because Moonlight dropped 17 and earlier. A phone with iOS 27 may be
too new for Xcode 26.3 to install on or debug; see the end of section 10.

## 4. Architecture

```
Marquee.app (SwiftUI, iOS 18, portrait and landscape)
├── Marquee            Swift: screens, protocol, players, touch pad
├── MPVKit 1.1.1       Swift package, static: films and music
└── Receiver.framework dynamic, Objective-C and C: Moonlight's stream receiver
                       with its own OpenSSL, opus and SDL3
```

Decisions already made. Do not reopen them unless one is proven impossible.

| Decision | Reason |
| --- | --- |
| SwiftUI, not Kotlin Multiplatform or Flutter | The two hard parts, video and stream, are native anyway |
| Moonlight's receiver as source, with our own screens | Its host list, pairing and settings are what Marquee replaces |
| The receiver is a **dynamic** framework that exports only its Objective-C classes | Keeps its OpenSSL away from MPVKit's. Use an exported symbols list with `_OBJC_CLASS_$_*` and `_OBJC_METACLASS_$_*` |
| No AV1 in the stream | It is the only user of FFmpeg in the receiver. Without it, FFmpeg leaves the receiver. H.264 and HEVC are enough |
| libmpv for films, not `AVPlayer` | `AVPlayer` cannot play MKV, nor converted films without length and ranges |
| mpv reads through our own `URLSession` (`mpv_stream_cb_add_ro`) | mpv given an `https` address does not check the pinned certificate |
| XcodeGen (`project.yml`) | A text file an agent can edit. Release 2.49.1 has a ready binary; Homebrew has it too |
| Token and stream key in the Keychain, `AfterFirstUnlockThisDeviceOnly` | Readable with the screen locked while music plays, and never in a backup |

MPVKit's own README calls it suitable for learning only. That is acceptable for a personal
app. Pin the exact version.

### Files

```
marquee-ios/
  project.yml  LICENSE  README.md  check.sh
  App/        MarqueeApp.swift  Look.swift  Info.plist  Fonts/  Assets.xcassets
  Link/       Home.swift (Keychain)  Marquee.swift (client)  Discovery.swift  Models.swift
  Screens/    Connect  Browse  Films  Film  Music  Pictures  Games  Search  Away  Settings
  Play/       MpvCore.swift  PinnedStream.swift  FilmPlayer.swift  MusicPlayer.swift
  Games/      GameSession.swift  StreamKey.swift  StreamScreen.swift  TouchPad.swift  Layouts.swift
  Receiver/   moonlight/ (copied files)  shim/ (our replacements)  exports.txt  ORIGIN.md
  Tests/      fake server and unit tests
```

| Android file | Becomes |
| --- | --- |
| `Marquee.kt`, `Connect.kt` | `Link/`, `Screens/Connect` |
| `Library.kt`, `Browse.kt`, `App.kt`, `Look.kt` | `Models.swift`, `Browse`, `MarqueeApp`, `Look.swift` |
| `Player.kt`, `Music.kt`, `Pictures.kt` | `Play/`, `Music`, `Pictures` |
| `Games.kt`, `TouchPad.kt` | `Games/` |

## 5. The server's protocol

The source is the authority: `crates/core/src/devices.rs`, `device_games.rs`, `server.rs`
(`serve_item`, `serve_film`, `item_url`). Field names are in
`apps/desktop/src/lib/api/contracts.ts` and in the `from(json)` functions of the Android app.

### Finding the server

UDP: send the eight bytes `marquee?` to port **47830**. Answer:
`{"app":"marquee","port":47830}`. The service uses the first free TCP port from 47830 to
47839. The question is always asked on 47830.

**On an iPhone do not rely on broadcasts**: Apple is understood to require a special
entitlement for sending them. Ask every address of the phone's own Wi-Fi subnet directly
instead (`getifaddrs`, interface `en0`): for a /24 that is 254 small packets, in three
rounds, 400 ms each. For a larger subnet ask only the /24 around the phone. Ignore answers
that are not this JSON. Typing an address must always be possible.

### Connection

- HTTPS over HTTP/1.1. No HTTP/2. No system proxy. Do not follow redirects.
- The certificate is self-signed for `marquee.local`. **Trust = SHA-256 of the
  certificate's DER bytes, compared with the saved value.** Ignore names and dates, but
  still verify the handshake signature. On iOS: a `URLSession` delegate
  that hashes the leaf certificate of `serverTrust` and answers `.useCredential` or
  `.cancelAuthenticationChallenge`.
- Pairing: accept any certificate for exactly one connection, remember its fingerprint,
  show its first eight hex digits as `A9D3 0552`, and pin it from then on. The server
  shows the same characters.

### Requests

| Request | Body | Answer |
| --- | --- | --- |
| `GET /hello` | | `{"app":"marquee","version":"0.0.0"}` |
| `POST /pair` | `{"code":"123456","name":"iPhone"}` | `{"id","token"}` |
| `POST /api/<command>` with `Authorization: Bearer <token>` | JSON object, `{}` when empty | JSON |

Codes last 180 seconds, work once, and end after five wrong guesses. The name has 1 to 60
characters. Errors are `{"code","message","context"}` with status 400, 401 (not paired
or removed), 403 (not available to devices) or 404. `message` is written for people:
show it.

| Command | Arguments | Answer |
| --- | --- | --- |
| `films` | | `{films: Film[], info: {[info_key]: FilmInfo}}` |
| `film_tracks` | `id` | `{audio: Track[], subtitles: Track[]}` |
| `film_speech` | `id`, `after` | `FilmSpeech`; read only |
| `films_position` | `id`, `position` in seconds | `null`. From 92 % on, the server marks it watched and resets the position |
| `films_watched` | `id`, `watched` | `null` |
| `music_albums` | | `MusicAlbum[]`; covers come inside as `cover_data_url` |
| `media_collections` | | `MediaCollection[]`; assets are `image` or `video` |
| `media_position` | `id`, `position` | `null` |
| `film_url`, `media_url` | `id` | a string such as `/film/<id>?key=…` |
| `music_url` | `track_id` | the same |
| `art_key` | | the key for all of `/art/` |
| `games` | | `Game[]`, see `struct Game` in `device_games.rs` |
| `game_play` | `id` | `null`; the start goes on in the background |
| `game_state` | | `{starting, ready, game, playing, error, port, app}` |
| `game_key` | | `{certificate, key, host}`: base64 DER, base64 PKCS#8 DER, PEM text |
| `game_here` | | `{here, next}`; ask every second while showing the game |
| `game_left` | | `null` |
| `game_stop` | | `null`; ends the game and lets it save |

`contracts.ts` does not list everything: `FilmInfo` also has `plots`, an object like
`episodes` with each episode's description. Treat unknown fields as fine and missing
optional ones as empty.

### Bytes

| Address | What |
| --- | --- |
| `/film/<id>?key=…` | The original file, any format, with ranges |
| `/film/<id>?key=…&start=<seconds>` | Converted to H.264/AAC MP4. No length, no ranges. Also `&audio=<track>`, `&burn=<track>`, `&enhance=1` |
| `/film/<id>?key=…&subtitles=<track>&start=0` | Text subtitles as WebVTT |
| `/music/<id>`, `/media/<id>` | The file, with ranges |
| `/art/<name>?key=<art_key>` | Pictures. `poster` and `cover` fields are the names. Also `back-<imdb>`, `logo-<imdb>` and `still-<imdb>-<season>-<episode>`; these can be 404 |

A track `id` of 1000 or more is a subtitle file beside the film. Below that it is a
stream inside the film, which mpv finds by itself in the original file.

A film may also have `added`, a time for sorting. Older servers do not send it.

### Behaviour to keep from Android

- 5 s to connect, 40 s for an answer. When the connection fails, search again and accept
  only a server with the saved fingerprint: a router may have given it a new address.
- 401 means the phone was removed: forget the token and return to pairing.
- When the server cannot be reached, show the away page and try again every 5 s.

## 6. Films, music and pictures

### One mpv core

- `PinnedStream.swift` registers the protocol `marquee` with `mpv_stream_cb_add_ro`. The
  address given to mpv holds only an internal number, never the `key=`.
- Original file: `size` from the first answer's length, `seek` starts a new `Range` request.
  Forward jumps under about 1 MB read on instead. Converted film: size unknown, seek
  unsupported.
- `read` blocks on mpv's thread. Fill a bounded buffer (about 8 MB) from the `URLSession`
  delegate, and suspend the task when it is full. `cancel` and `close` must wake a blocked
  `read` and cancel the request: that is what stops a conversion on the server.
- Call mpv from one serial queue, never from inside its callbacks. Picture: `vo=gpu-next`,
  `gpu-api=vulkan`, `gpu-context=moltenvk`, `hwdec=videotoolbox`, `wid` = a `CAMetalLayer`.
  MPVKit's `Demo/Demo-iOS/Demo-iOS/Player/Metal` (tag 1.1.1) shows a working set-up.

### Films

- Play the original first. On an error that is not the network's, ask for the conversion
  with `&start=<seconds>` once. In a conversion the shown time is `start` plus mpv's time,
  the length comes from the film's data, and every seek opens a new address.
- Subtitles inside an original are mpv's own tracks. For ids of 1000 and more, and in a
  conversion, get the WebVTT with the app's client, write it to a temporary file, `sub-add`.
- Send `films_position` every 10 s, on pause, and at the end. **Before the first real time,
  send nothing**, or a failed start erases the resume point.
- Controls: back 10 s, forward 30 s, sound track, subtitles, next-episode card in the last
  30 s. Keep the screen on while playing. Pause in the background.

### Music and pictures

- The same core without video (`vid=no`), which also plays OGG and FLAC. `AVAudioSession`
  category `playback`, `UIBackgroundModes` = `audio`, `MPNowPlayingInfoCenter` and
  `MPRemoteCommandCenter`. Pause when headphones are unplugged or a call comes.
- A film or game pauses the music.
- Pictures: an image loader over the pinned client with a memory and a disk cache. The disk
  cache key is the picture's name **without** `key=`. `spoiler` pictures stay covered until
  opened. Videos in collections are left out, as on Android.

## 7. Games

### Taking Moonlight's receiver

```
https://github.com/moonlight-stream/moonlight-ios
commit e4ba712, submodule moonlight-common-c at b9260364
python3 setup-deps.py          # libraries, release tag v4 of moonlight-mobile-deps
```

Write both commits and every change into `Receiver/ORIGIN.md`.

| Take | Do |
| --- | --- |
| `moonlight-common-c` with `enet`, `nanors` | As it is. Copy the source list and flags from `moonlight-common.xcodeproj`, including `__APPLE_USE_RFC_3542` |
| `Stream/` | Remove AV1 and the FFmpeg includes from `VideoDecoderRenderer.m`, and its iOS 27 branch in `createDisplayLink`. Offer H.264 and HEVC only |
| `Network/HttpManager`, `HttpRequest`, `HttpResponse`, `ServerInfoResponse`, `AppListResponse`, `IdManager` | Keep. Drop pairing, discovery, wake-on-LAN and box art |
| `Input/ControllerSupport`, `Controller` | Keep |
| `Input/StreamView`, `OnScreenControls`, all of `ViewControllers/`, `Database/` | Leave out: they hold the other iOS 27 code and Moonlight's own screens |

Small replacements in `shim/`, with the same class names, so the kept files stay close to
the original:

- `CryptoManager`: `generateKeyPairUsingSSL` does nothing, `copyClientIdentity` returns our
  identity, `derCert:matchesPinnedSelfSignedDerCert:` is copied from the original.
- `DataManager`/`TemporarySettings`: fixed values. `onscreenControls` must not be "off", or
  `ControllerSupport` does not count the touch pad as a controller.
- `TemporaryHost`: `isCaTrustedServerId:` returns `NO`.
- `StreamView`: a plain `UIView` with the methods that the renderer calls.

The compiler will name anything missed. Prefer a shim to editing a copied file.

### The stream identity

`game_key` gives `{certificate, key, host}`. Build a PKCS#12 in memory with OpenSSL's
`PKCS12_create` inside the receiver, with a random password, 3DES and a SHA-1 MAC (the form
that was tested), then `SecPKCS12Import` to get the `SecIdentity`. `host` is PEM; Moonlight
compares `serverCert` as **DER**, so decode it.

Prove this on iOS first in M4, with a unit test, before touching the picture.

### Starting a game

1. `game_play {id}`.
2. `game_state` every 500 ms, at most 600 times: the first start of a console prepares its
   emulator. Show `error` if there is one. Go on at `ready`.
3. `game_key`, then `/serverinfo` and `/applist` through `HttpManager`. Find the app whose
   name is `app` from `game_state`. `PairStatus` must be `1`.
4. `StreamConfiguration`: `host` = `<address>:<port>` with `port` from `game_state`,
   `httpsPort` from serverinfo, 1920 × 1080, 60 fps, 20,000 kbit/s (Android's defaults), stereo,
   `multiController` on, `playAudioOnPC` off, `gamepadMask` from `ControllerSupport`.
   Quality choices come later, in Settings.
5. `StreamManager` with our view and callbacks, on an `NSOperationQueue`.
   `StreamFrameViewController.m` shows the order of calls; do not use the class.
6. While it shows: `game_here` every second. On `here: false`, stop and say that the game
   moved to `next`. The server frees a silent phone's place after 4 s.
7. On leaving for any reason, going to the background included: `stopStream`, then
   `game_left` inside a `beginBackgroundTask`. The game stays on the server, so show
   **Continue** and **End game** ("Unsaved progress is lost"), which is `game_stop`.

Force landscape, hide the home indicator, and defer the system edge gestures
(`preferredScreenEdgesDeferringSystemGestures`), or a thumb at the edge leaves the game.

Moonlight's failure texts tell people to forward ports and its `connectionTerminated` asks
an outside test server. Leave both out: use section 9.

### Touch pad

Port `TouchPad.kt` exactly: a layout per console, places in points from the corners,
scale `min(1, height / 360)`, 14 points of slack around a button, dead zone 0.22, sliding
from button to button, one control per finger. Draw it in one `UIView` with multitouch on.
Use the safe area's larger side inset on both sides.

Send through `ControllerSupport.getOscController`: set the buttons, triggers (0 or 255) and
sticks (± 0x7FFE), then `updateFinished:`. Send one empty state when the stream starts,
because many emulators look for controllers only then. Hide the pad while a real controller
is connected (`GCController`).

A game with `streams: false` is shown with the text that it plays on the computer.

## 8. Milestones

### M0. Xcode, and an empty app

- **ASK** the owner to install Xcode: it needs their Apple ID.
  <https://developer.apple.com/download/all/>, **Xcode 26.3 Universal** (2.87 GB,
  `Xcode_26.3_Universal.xip`, sha1 `cebf05ec2920111830af5e08a45f07961e36bfd6`). Not the
  App Store's version and not "Apple silicon": neither runs here. Keep 50 GB free.
- `sudo xcode-select -s /Applications/Xcode.app`, accept the licence, then
  `xcodebuild -downloadPlatform iOS -architectureVariant universal`, so that the simulator
  works on Intel.
- **ASK** before installing XcodeGen. Create the project of section 4 with an empty
  receiver. Bundle id: one that belongs to the owner.
- `Info.plist`: `NSLocalNetworkUsageDescription` "Marquee connects to your Marquee computer
  on the home network."; `NSAppTransportSecurity` → `NSAllowsLocalNetworking`;
  `UIBackgroundModes` → `audio`.

**Accept:** an app that says "Marquee" opens in the iPhone simulator; it also builds for
`generic/platform=iOS` without signing (`CODE_SIGNING_ALLOWED=NO`), which proves that the
phone's libraries link; `check.sh` does both and runs one test.

### M1. Find, pair, stay connected

- `Link/`, Connect, Away and Settings (server address, version, **Forget this server**).
- Pairing: found servers and **always** an address field; the check characters; the code.
  The code is on the server under **Settings → Local sharing → TV and phone → Show code**.
- Ask for the local network only when the owner starts a search, so the reason is clear.

**Accept:** tests against a fake TLS server for a wrong code, an expired code, a changed
certificate (refused, and the token was not sent), a removed device, and a new address with
the same fingerprint. In the simulator: paired with the owner's server, and still connected
after a restart of the app.

### M2. Browse, pictures

- Colours, font (Manrope, from the Android repository) and shelves from `Look.kt` and
  `Library.kt`. Tabs at the bottom: Home, Films, Music, Pictures, Games. Search.
- Film page, series page with seasons and episodes, mark watched. Films with
  `available: false` are hidden, as on Android.
- Pictures: wall and full-screen viewer with swipe and zoom.

**Accept:** unit tests for the shelf rules (continue watching, next episode). In the simulator:
the library matches the server's; a missing picture leaves a clean placeholder; scrolling
stays smooth.

### M3. Films and music

Section 6. Start with one MKV and the core alone. Whether MPVKit's Metal picture works in an
Intel simulator is not known: if it does not, use `hwdec=no` or the OpenGL player of MPVKit's
demo there, and keep the planned set-up for phones.

**Accept, in the simulator:** an MP4 and an MKV play; seeking to the middle takes a few seconds
at most; sound track and subtitles change, a subtitle file beside the film included; a film
that needs conversion plays and seeks; the position matches the server's Films page and
resumes; the end marks it watched; closing the player stops the server's conversion. An
album plays on while another app is in front. Only a phone can prove the lock screen. Test: a player
that fails at once does not change the saved position.

### M4. Games

In this order: receiver compiles and links beside MPVKit → identity test → `/serverinfo`
answers with `PairStatus` 1 → picture → sound → controller → touch pad.

**Accept, in the simulator:** a game listed as working in
[private screen](HEADLESS_STREAMING.md#consoles-on-a-tv-or-phone) plays with picture, sound,
touch (the mouse, one finger) and a controller connected to the Mac; leaving and **Continue** returns to the same place; **End game**
works; a second paired device, or a second simulator, takes the game over and gives it back; a film still plays
afterwards (proves the two sets of libraries do not disturb each other). Tests: the order of
requests, `error` while starting, the timeout, `here: false`, and each layout's buttons.

### M5. Finish

- Go through the Android app's source file by file and tick off every page, button and
  message. What is missing is built or listed as a difference.
- Every row of section 9 tried once. Stream quality in Settings. VoiceOver labels on
  buttons, larger text on the browsing pages.
- `README.md`: build, run in the simulator, install on a phone, pair, remove. App icon from the Android
  repository.

**Accept:** the definition of done, all six points, with a list of what no phone has tested.

## 9. Failures the app must explain

| Situation | What to show |
| --- | --- |
| No server found | "No Marquee computer answered. Type its address: on that computer, Settings → Local sharing → TV and phone" |
| Local network refused | iOS gives no clear error. After a failed search also say: "Check that Marquee is on in Settings → Privacy & Security → Local Network", with a button to Settings |
| Phone on mobile data or another Wi-Fi | "Connect to your home Wi-Fi" |
| Server off or asleep | "Cannot reach your computer", trying again every 5 s; keep the pairing |
| Other certificate | "This is another computer, or Marquee was reinstalled there. Pair again only if you know why." Never continue by itself |
| Device removed | "This iPhone was removed on the computer. Pair it again" |
| VPN active | Suggest allowing local network access in the VPN app |
| Film missing on the server, game start refused | The server's message |
| Stream does not connect | "Your computer's firewall must allow, from the home network, TCP 47984, 47989, 48010 and UDP 47999, 48100, 48200." Browsing needs TCP and UDP 47830 |

## 10. Testing

Everything is developed in the simulator. For M3 and M4 use the owner's real server: a Marquee server on this Mac cannot
stream games, and needs `ffprobe` and `timeout` for films.

For M1 a throwaway server on this Mac is handy (Node 22 and pnpm are needed; the Mac has
Node 14, so **ASK** before installing):

```bash
(cd apps/desktop && pnpm install --frozen-lockfile && pnpm build)
cargo build --locked -p marquee-cli -p marquee-manager
mkdir -p -m 700 /tmp/mq-run
XDG_RUNTIME_DIR=/tmp/mq-run ./target/debug/marquee --data-dir /tmp/mq-data run web --no-open --port 47920
```

Open the private link it prints, then **Settings → Local sharing**. In the simulator type
the address `127.0.0.1:47830`.

### On a real phone, if there is one

- Turn on Developer Mode (Settings → Privacy & Security), trust the Mac, and sign with an
  Apple ID as a personal team. With a free account the app stops after 7 days and must be
  installed again.
- If Xcode refuses because the phone's iOS is newer: build for `generic/platform=iOS`, sign,
  and install with `xcrun devicectl device install app`, which does not need the debugger.
  Not tested.
- Try first: a film, a game with two thumbs, music with the screen locked, finding the
  server.

## 11. Progress

| Milestone | State | Evidence |
| --- | --- | --- |
| M0 | Done | `./check.sh` exited 0: simulator unit test passed, `generic/platform=iOS` with `CODE_SIGNING_ALLOWED=NO` built. Device app links Receiver.framework dynamically in Frameworks/, mpv symbols in Marquee.debug.dylib, both arm64, Receiver exports only Objective-C class symbols. Launched on iPhone 17 Pro simulator, iOS 26.3. Not tested on a phone. |
| M1 | Done | `./check.sh` exited 0: 18 simulator tests against a fake TLS server (wrong and expired code, changed certificate refused with no request and no token sent, removed device, new address with the same fingerprint), unsigned iPhone build succeeded. In the iPhone 17 Pro simulator, iOS 26.3: paired with the owner's server, and connected again by itself after the app was closed and restarted. Not tested on a phone; the local network permission question was not seen in the simulator. |
| M2 | Done | `./check.sh` exited 0: 34 simulator tests, unsigned iPhone build succeeded. iPhone 17 Pro simulator, iOS 26.3, owner's server, read only: Home, Films, Music, Pictures, Games, Search and Settings, upright and landscape. iPhone 16e simulator with a stand-in server: film and series pages, mark as watched, picture viewer, server stopped, device removed, changed certificate. As on Android, films with `available: false` are hidden. The owner's server has no films, so film pages were not seen with real ones. Scrolling and memory on long lists were not measured. Not tested on a phone. |
| M3 | Not started | |
| M4 | In progress | `./check.sh` exited 0: 55 simulator tests, unsigned iPhone build succeeded. iPhone 17 Pro simulator, iOS 26.3, with the owner's server: Vanishing Point (Dreamcast) streamed as HEVC 1920x1080 at 60 frames a second with no invalid audio packets, touch buttons over the picture, START, D-pad and A led into a race, menu, Leave and Continue to the same race. Later starts showed the slow-connection notice. Still open: how sound is heard, steering and driving in a race, End game against the server, a real controller, the pen for DS games, takeover by a second device. Not tested on a phone. |
| M5 | Not started | |
