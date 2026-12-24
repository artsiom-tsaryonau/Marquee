"""Stands beside a streamed game: its controllers, and the mouse pointer out of the way.

    stage.py PADS COMMAND...

PADS becomes the game's /dev/input. Wolf makes controllers for the whole computer, and only
those are linked there, as they come and go."""
import ctypes
from pathlib import Path
import signal
import subprocess
import sys
import time

DEVICES = Path('/proc/bus/input/devices')


def streamed(text):
    """The event files of Wolf's controllers."""
    found = set()
    for device in text.split('\n\n'):
        lines = device.splitlines()
        name = next((line for line in lines if line.startswith('N: Name=')), '')
        handlers = next((line for line in lines if line.startswith('H: Handlers=')), '')
        words = handlers.partition('=')[2].split()
        # A pad's touch surface and motion sensor have no joystick handler.
        if name.startswith('N: Name="Wolf ') and any(word.startswith('js') for word in words):
            found.update(word for word in words if word.startswith('event'))
    return found


def link(pads, wanted):
    there = {path.name for path in pads.glob('event*')}
    for name in there - wanted:
        (pads / name).unlink(missing_ok=True)
    for name in wanted - there:
        (pads / name).symlink_to('all/' + name)
    return bool(wanted)


class Pointer:
    """It starts in the top left corner, where emulators unfold their menus."""

    def __init__(self):
        self.x = ctypes.CDLL('libX11.so.6')
        self.x.XOpenDisplay.restype = ctypes.c_void_p
        self.x.XDefaultRootWindow.restype = ctypes.c_ulong
        self.display = ctypes.c_void_p(self.x.XOpenDisplay(None))
        if not self.display:
            raise OSError('No X display')
        self.root = ctypes.c_ulong(self.x.XDefaultRootWindow(self.display))

    def park(self):
        """Only from the corner: a mouse in use is left alone. The corner is a small area,
        because a first window smaller than the screen leaves the pointer at 10, 10."""
        window, where = ctypes.c_ulong(), [ctypes.c_int() for _ in range(4)]
        mask = ctypes.c_uint()
        self.x.XQueryPointer(self.display, self.root, ctypes.byref(window), ctypes.byref(window),
                             *[ctypes.byref(value) for value in where], ctypes.byref(mask))
        if max(where[0].value, where[1].value) <= 16:
            width = self.x.XDisplayWidth(self.display, 0)
            height = self.x.XDisplayHeight(self.display, 0)
            self.x.XWarpPointer(self.display, ctypes.c_ulong(0), self.root, 0, 0, 0, 0,
                                width - 2, height - 2)
            self.x.XSync(self.display, 0)


def main(pads, command):
    pads = Path(pads)
    try:
        pointer = Pointer()
    except OSError as error:
        print('The pointer stays where it is:', error, file=sys.stderr)
        pointer = None
    # Many emulators only look for controllers when they start. A device with a remote
    # control has none, so do not wait long.
    until = time.monotonic() + 3
    while not link(pads, streamed(DEVICES.read_text())) and time.monotonic() < until:
        time.sleep(0.1)
    if pointer: pointer.park()
    game = subprocess.Popen(command)
    signal.signal(signal.SIGTERM, lambda *_: game.terminate())
    while game.poll() is None:
        link(pads, streamed(DEVICES.read_text()))
        if pointer: pointer.park()
        time.sleep(0.5)
    return game.returncode if game.returncode >= 0 else 128 - game.returncode


if __name__ == '__main__':
    raise SystemExit(main(sys.argv[1], sys.argv[2:]))
