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
| Mesen (NES, SNES) | Works: Super Mario Bros. running and jumping; Yoshi's Island to its title. Open: SELECT has no button in Mesen's own defaults; SNES X and Y not checked |
| Mesen (GB, GBC, PC Engine) | Offered, same emulator; not checked yet |
| Xenia (Xbox 360) | Starts with Stream; its controller has not been checked, so not offered on devices |
| RMG (N64), Dolphin (GameCube) | Set up for the keyboard only: need controller settings |
| All others | Not tried |

To add one: play it once from the phone, set the emulator's controller settings if
needed, add the console's buttons to `TouchPad.kt` in the app, then set the flag.
