"""Keeps the private screen open for one game, which Marquee starts outside this container."""
import fcntl
import json
import os
from pathlib import Path
import shutil
import signal
import time

# How long Marquee gets to start the game.
PATIENCE = 60
ALSA = Path('/usr/lib64/alsa-lib/libasound_module_pcm_pulse.so')


def describe(environment):
    """What the game needs to know to appear here and be heard here."""
    screen = {'display': environment['WAYLAND_DISPLAY'], 'sink': environment['PULSE_SINK']}
    for name, usual in [('width', 1920), ('height', 1080), ('refresh', 60)]:
        value = environment.get('GAMESCOPE_' + name.upper(), '')
        screen[name] = int(value) if value.isdigit() and int(value) else usual
    return screen


def held(lease):
    with lease.open('a') as file:
        try:
            fcntl.flock(file, fcntl.LOCK_SH | fcntl.LOCK_NB)
        except BlockingIOError:
            return True
    return False


def wait(screen, lease, patience=PATIENCE, pause=0.25):
    """Until the game has let go of its lock, or Marquee has taken the invitation back."""
    until = time.monotonic() + patience
    while not held(lease):
        if not screen.exists() or time.monotonic() > until:
            return
        time.sleep(pause)
    while held(lease):
        time.sleep(pause)


def main():
    os.umask(0o077)
    runtime = Path(os.environ['XDG_RUNTIME_DIR'])
    described = describe(os.environ)
    if not (runtime / described['display']).is_socket():
        raise RuntimeError('Private Wolf display is unavailable')
    signal.signal(signal.SIGTERM, lambda *_: exit(0))
    # A game may still have the old file loaded, so that one is replaced and not written to.
    shutil.copy(ALSA, runtime / 'alsa-pulse.new')
    (runtime / 'alsa-pulse.new').replace(runtime / 'alsa-pulse.so')
    screen = runtime / 'screen.json'
    new = runtime / 'screen.new'
    new.write_text(json.dumps(described))
    new.replace(screen)
    try:
        wait(screen, runtime / 'game.lock')
    finally:
        screen.unlink(missing_ok=True)


if __name__ == '__main__':
    main()
