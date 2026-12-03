#!/usr/bin/env python3
"""Exercise direct reads and consent boundaries in real PTYs using local fixtures."""
import codecs
import re
import fcntl
import json
import os
import pty
import select
import struct
import subprocess
import tempfile
import termios
import time
from pathlib import Path


from terminal_harness import Terminal


def calls(path):
    return path.read_text().splitlines() if path.exists() else []


with tempfile.TemporaryDirectory() as directory:
    root = Path(directory)
    log = root / 'calls.txt'
    profile = root / 'library.toml'
    profile.write_text(Path('profiles/mock-library.toml').read_text().replace(
        'args = ["examples/mock_server.py"]',
        'args = ' + json.dumps(['examples/mock_server.py', '--call-log', str(log)])))
    app = Terminal(['--allow-stdio', '--read-only', '--allow-read', 'shelves',
                    '--allow-read', 'books', 'profiles', 'run', str(profile)], root)
    try:
        app.wait('Navigation')
        assert calls(log) == []  # Startup discovery never executes a tool.
        app.send(b'\r')
        app.wait('Systems')
        assert calls(log) == ['shelves']
        app.send(b'\x1b[15~')  # F5 reconnect; discovery must not retry reads.
        app.wait('Reconnected')
        assert calls(log) == ['shelves']
        app.send(b'\x06')
        app.wait('Filter loaded rows', row=3)
        app.send(b'fiction\r')
        app.wait('loaded rows match')
        assert calls(log) == ['shelves']
        assert 'Fiction' in app.screen.text()
        assert 'Systems' not in app.screen.text()
        app.send(b'\r')
        app.wait('Small Systems')
        assert calls(log) == ['shelves', 'books']
        app.send(b'\x7f')  # Backspace restores the cached prior page.
        app.wait('Shelves', row=3)
        assert 'Books' not in app.screen.text(3)
        assert calls(log) == ['shelves', 'books']
        app.send(b'\r')
        app.wait('Small Systems')
        assert calls(log) == ['shelves', 'books', 'books']
        app.send(b'a')
        app.wait('Write a note (fixture only)')
        app.send(b'r')
        app.send(b'\x15' + b'{"book":"b1","note":"fixture only"}\r')
        app.wait('Read-only')
        assert 'annotate' not in calls(log)
    finally:
        app.close()

    log.unlink()
    app = Terminal(['--allow-stdio', '--allow-read', 'shelves', '--allow-read', 'books',
                    'profiles', 'run', str(profile)], root)
    try:
        app.wait('Navigation')
        app.send(b'\r')
        app.wait('Systems')
        app.send(b'\r')
        app.wait('Small Systems')
        app.send(b'a')
        app.wait('Write a note (fixture only)')
        app.send(b'r')
        app.send(b'\x15' + b'{"book":"b1","note":"fixture only"}\r')
        app.wait('Approve this operation?', row=3)
        assert 'annotate' not in calls(log)
        app.send(b'n')
        app.wait('Arguments', row=3)
        assert 'annotate' not in calls(log)
        # Resubmit via raw JSON because cancelling preserves the form's fields.
        app.send(b'r')
        app.send(b'\x15' + b'{"book":"b1","note":"fixture only"}\r')
        app.wait('Approve this operation?', row=3)
        app.send(b'y')
        app.wait('saved')
        assert calls(log).count('annotate') == 1
    finally:
        app.close()

    # A wholly unrelated HTTP service uses external URL-scoped permissions.
    log.unlink()
    server = subprocess.Popen(['python3', 'examples/mock_server.py', '--http', '0',
                               '--domain', 'weather', '--call-log', str(log)],
                              stdout=subprocess.PIPE, text=True)
    try:
        port = server.stdout.readline().strip()
        assert port.isdigit()
        url = f'http://127.0.0.1:{port}/mcp'
        config = root / 'mcp-tui'
        config.mkdir()
        (config / 'permissions.toml').write_text(
            f'version = 1\n[[servers]]\nurl = "{url}"\napproved_reads = ["forecast"]\n')
        weather = root / 'weather.toml'
        weather.write_text(f'''[profile]
name = "Weather fixture"
version = 1
[server]
transport = "http"
url = "{url}"
[[views]]
id = "forecast"
title = "Forecast"
tool = "forecast"
renderer = "detail"
extract = "/structuredContent"
''')
        app = Terminal(['profiles', 'run', str(weather)], root)
        try:
            app.wait('Navigation')
            assert calls(log) == []
            app.send(b'\r')
            app.wait('Portland')
            assert calls(log) == ['forecast']
            app.send(b'\x1bOQ')  # F2 opens the exact executed arguments.
            app.wait('Arguments', row=3)
            app.send(b'\r')
            app.wait('Edit', row=3)
            app.send(b'\x15Seattle\r')
            app.wait('Arguments', row=3)
            app.send(b'x')
            app.wait('Completed')
            assert 'Seattle' in app.screen.text()
            assert calls(log) == ['forecast', 'forecast']
            app.send(b'\x1bOQ')
            app.wait('Arguments', row=3)
            app.send(b'j\r')
            app.wait('Choose value', row=3)
            app.send(b'j\r')
            app.wait('Arguments', row=3)
            app.send(b'j x')  # Boolean toggle, then submit typed arguments.
            app.wait('Completed')
            assert 'fahrenheit' in app.screen.text()
            assert '"verbose": true' in app.screen.text()
            assert calls(log) == ['forecast', 'forecast', 'forecast']
        finally:
            app.close()
    finally:
        server.terminate()
        server.wait(timeout=5)
print('Terminal smoke passed: direct reads, Enter navigation, cached Back, write denial/confirmation, HTTP permissions and argument editing.')
