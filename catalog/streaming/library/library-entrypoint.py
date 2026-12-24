"""Publish one reviewed library launch slot in the owned, paired Wolf host."""
import base64
import fcntl
import json
import math
import os
from pathlib import Path
import runpy
import tomllib

APP = {'title': 'Marquee library game', 'start_virtual_compositor': True,
       'start_audio_server': True,
       'runner': {'type': 'process', 'run_cmd': '/usr/bin/python3 /opt/marquee-wolf/library-game.py'}}
TEST = 'Marquee streaming test'
KNOWN = {
    TEST: '/bin/sleep 2147483647',
    'Marquee Sonic pilot': '/usr/bin/python3 /opt/marquee-wolf/game.py',
    'Marquee Vanquish pilot': '/usr/bin/python3 /opt/marquee-wolf/xenia-game.py',
    APP['title']: APP['runner']['run_cmd'],
}


# The owner's TV and phones, which share one certificate, are one client of the host.
DEVICES = 'marquee-devices'


def devices(clients, certificate):
    """Only the certificate this start was given counts; without one they stay out."""
    clients = [client for client in clients if client.get('app_state_folder') != DEVICES]
    if certificate:
        base64.b64decode(certificate, validate=True)
        lines = [certificate[i:i + 64] for i in range(0, len(certificate), 64)]
        pem = '\n'.join(['-----BEGIN CERTIFICATE-----', *lines, '-----END CERTIFICATE-----', ''])
        clients.append({'client_cert': pem, 'app_state_folder': DEVICES})
    return clients


def inline(value):
    if isinstance(value, (str, bool)) or type(value) is int:
        return json.dumps(value, ensure_ascii=True)
    if type(value) is float and math.isfinite(value):
        return json.dumps(value)
    if isinstance(value, list):
        return "[" + ", ".join(inline(item) for item in value) + "]"
    if isinstance(value, dict):
        return "{" + ", ".join(json.dumps(key) + " = " + inline(item)
                                for key, item in value.items()) + "}"
    raise RuntimeError("Unsupported value in the reviewed host configuration")


def configure(path, certificate=''):
    text = path.read_text()
    if len(text.encode()) > 1024 * 1024:
        raise RuntimeError('Host configuration exceeds the review limit')
    data = tomllib.loads(text)
    profiles = data.get('profiles', [])
    if len(profiles) != 1 or not isinstance(data.get('gstreamer'), dict):
        raise RuntimeError('Expected the owned single-profile Wolf host')
    apps = profiles[0].get('apps', [])
    if not apps or len({a.get('title') for a in apps}) != len(apps):
        raise RuntimeError('Invalid owned host catalogue')
    for app in apps:
        if app.get('runner') != {'type': 'process', 'run_cmd': KNOWN.get(app.get('title'))}:
            raise RuntimeError('Refusing to replace an unrelated host app')
    # Retire fixed game slots: their old inputs are not mounted in this host.
    test = [a for a in apps if a['title'] == TEST]
    saved = path.with_name('test-stream.json')
    if certificate:
        # The test stream makes a mouse and a keyboard for the whole computer, and this host
        # may make input devices: other devices do not get it.
        if test: saved.write_text(json.dumps(test))
        test = []
    elif not test and saved.exists():
        test = json.loads(saved.read_text())
    profiles[0]['apps'] = test + [APP]
    data['paired_clients'] = devices(data.get('paired_clients', []), certificate)
    result = '\n'.join(json.dumps(k) + ' = ' + inline(v) for k, v in data.items()) + '\n'
    if tomllib.loads(result) != data:
        raise RuntimeError('Host configuration did not round-trip')
    if not path.with_suffix('.before-library.toml').exists():
        with path.with_suffix('.before-library.toml').open('x') as out: out.write(text)
    temporary = path.with_suffix('.library-new')
    with temporary.open('x') as out:
        out.write(result); out.flush(); os.fsync(out.fileno())
    temporary.replace(path)


if __name__ == '__main__':
    os.umask(0o077)
    with Path('/state/library-host.lock').open('a') as lock:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        configure(Path('/state/config.toml'), os.environ.get('MARQUEE_DEVICES', ''))
        runpy.run_path('/opt/marquee-wolf/entrypoint.py', run_name='__main__')
