# Playing a game on a private screen

Updated 2026-12-24. **Stream** beside Play, and **Play** on a paired TV or phone, run a
game on a screen of its own: no window on the desktop, no sound from this computer. The
picture and sound go to the Moonlight viewer here or to the
[TV and phone app](MEDIA_LIBRARY.md#games-on-a-tv-or-phone).

## How it works

| Part | Where | What it does |
| --- | --- | --- |
| Wolf, in a rootless Podman container | [library-game.py](../catalog/streaming/library/library-game.py) | Owns the screen, the sound and the stream. Describes the screen in `screen.json` and keeps it for as long as the game holds `game.lock` |
| The game, on this computer | [stage.rs](../crates/core/src/streaming/stage.rs) | Started by the same command as Play, inside Gamescope on Wolf's screen and a `bwrap` sandbox |
| A helper beside the game | [stage.py](../catalog/streaming/library/stage.py) | Hands over the streamed controllers and moves the mouse pointer out of the corner, where emulators unfold their menu bar |
| Lifetime, play time, ownership | [headless.rs](../crates/core/src/streaming/headless.rs) | One game at a time; reconnecting; ending; recovery after Marquee restarts |

Because the command is the local one, any installed emulator can start this way and
**settings and saves are the same as in local Play**. Streamed saves made before
2026-12-24 were separate; they stay untouched in
`<streaming folder>/streaming/library/profiles`.

- **What the game can reach.** Only the streamed controllers, only the private sound
  output. The desktop's Wayland and PipeWire sockets and `/dev/snd` are hidden from it.
  Its files are not restricted further than in local Play.
- **Emulators built from source** (BlastEm, melonDS, FinalBurn Neo, mGBA) already live
  in a container of their own, which cannot be put into a second one. Their `AppRun`
  closes itself off when `MARQUEE_STAGE` is set.
- **Flatpak emulators** are refused: choose Marquee's own for that game.
- **Closing the viewer** keeps the game running, and Stream reconnects to it. **End game**
  asks the emulator to close and waits for it, so that saves are written.
- The emulator's messages are in `<data dir>/logs/launch/streamed.log`.

It needs `gamescope`, `bubblewrap`, `podman` and Python, a built Wolf host, and pairing
once ([streaming setup](STREAMING.md)).

## Consoles on a TV or phone

A stream carries an Xbox controller. A console is offered on devices when its
emulator takes that controller without setup: `"gamepad": true` in
[catalog/emulators](../catalog/emulators). The others are listed there to look at.

| Emulator | State on 2026-12-24 (Android emulator) |
| --- | --- |
| BlastEm (Mega Drive) | Works: Sonic 2, picture, sound, buttons, moving from phone to TV |
| Mesen (NES, SNES) | Works: Super Mario Bros. running and jumping; SELECT in a cartridge menu; Yoshi's Island with Y. Mesen's own controller defaults leave SELECT, X and Y dead, so Marquee writes the settings |
| Mesen (GB, GBC, PC Engine) | GBC works: Oracle of Seasons to "Pick a file". GB and PC Engine: same settings, not played |
| Xenia (Xbox 360) | Works: Crazy Taxi driven with the stick and RT; Sonic Adventure to its intro. Not checked in a game: LT, bumpers, right stick, stick clicks |
| DuckStation (PS1) | Works: Crash Bandicoot Warped with arrows, left stick, ✕, □ and START |
| PCSX2 (PS2) | Works: Soulcalibur II into an Arcade fight with arrows, ✕ and START. Sticks not checked |
| RPCS3 (PS3) | Works: Journey, walking and turning the camera with the sticks |
| RMG (N64) | Works: Ocarina of Time, walking, Z, R, C-up, A and START. The C buttons are the right stick, Z the left trigger |
| Dolphin (GameCube) | Works: Metroid Prime, walking, shooting, free look, map and pause; from the TV with a controller also B, L with the stick, and the C-stick on the map |
| Flycast (Dreamcast) | Works: Vanishing Point driven with R. Steering with the stick not checked |
| PPSSPP (PSP) | Works: Persona 3 Portable, ✕, ○, START and arrows. The stick did nothing in its menus; not checked in play |
| melonDS (DS) | Works: Pokémon Platinum with buttons, and the finger as the pen on the lower screen |
| Ymir (Saturn) | Works: Daytona USA through its menus, with sound. No race driven |
| FinalBurn Neo (Neo Geo) | Works: Metal Slug 5, COIN, START and all four buttons |
| Cemu (Wii U) | Works: Super Smash Bros., menus with the stick and A. The finger is the pen; not checked |
| Eden (Switch) | Breath of the Wild starts and shows its opening; walking not reached yet |
| xemu (Xbox) | Works: Forza Motorsport, menus to choosing a car. No race driven |
| All others (PS4, PS5, PS Vita, 3DS, Windows) | Not tried |

To add one: play it once from the phone, set the emulator's controller settings if
needed, add the console's buttons to `TouchPad.kt` in the app, then set the flag.

How the controller reaches each emulator (`crates/core/src/pads.rs`, unless said otherwise):

- **By itself:** Xenia, PPSSPP, Flycast, Ymir.
- **Beside the keyboard, in settings both kinds of play share:** Mesen, DuckStation, PCSX2,
  N64, GameCube, Cemu. A layout with a controller chosen by hand stays as it is.
- **Only while streamed**, because the emulator takes one device per player: RPCS3 through
  `stream_args` in its entry, which choose the input profile `marquee-stream`; Eden and
  xemu through settings that `for_stream` writes and the next start puts back
  (`*.before-stream`); FinalBurn Neo through a second settings folder in its `AppRun`.
- melonDS reads raw joystick numbers; the first settings file has them.

Every controller arrives as the same Xbox pad, whatever the owner holds. The device
announces it as soon as the picture connects, because many emulators look for
controllers only when they start.

Sound: Ymir's SDL knows only ALSA, so a streamed game gets an ALSA setup of its own that
leads to the private sound output. Its plug-in comes from the streaming container.

**"Port 47984 is in use by another program"** can appear although nothing listens
there: the ports lie in the range Linux hands to outgoing connections, and one of
those had taken it (seen 2026-12-24, a connection of the k3s cluster). It is free again
about a minute after that connection ends. To prevent it, reserve the ports once, as root:
`net.ipv4.ip_local_reserved_ports = 47984,47989,47999,48010,48100,48200` in a file in
`/etc/sysctl.d/` (not tried yet).
