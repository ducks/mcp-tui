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


class Screen:
    """Small VT screen model for the cursor-addressed ASCII fixture views."""
    def __init__(self):
        self.cells = [[' '] * 120 for _ in range(32)]
        self.row = self.col = 0
        self.pending = ''
        self.decoder = codecs.getincrementaldecoder('utf-8')('replace')

    def feed(self, data):
        self.pending += self.decoder.decode(data)
        while self.pending:
            if self.pending.startswith('\x1b['):
                match = re.match(r'\x1b\[([0-?]*)([ -/]*)([@-~])', self.pending)
                if not match:
                    break
                self.pending = self.pending[match.end():]
                params, _, command = match.groups()
                if params.startswith('?'):
                    continue
                values = [int(v) if v else 0 for v in params.split(';')]
                n = values[0] or 1
                if command in ('H', 'f'):
                    self.row = min(31, n - 1)
                    self.col = min(119, (values[1] or 1) - 1 if len(values) > 1 else 0)
                elif command == 'G': self.col = min(119, n - 1)
                elif command == 'A': self.row = max(0, self.row - n)
                elif command == 'B': self.row = min(31, self.row + n)
                elif command == 'C': self.col = min(119, self.col + n)
                elif command == 'D': self.col = max(0, self.col - n)
                elif command == 'J' and values[0] in (2, 3):
                    self.cells = [[' '] * 120 for _ in range(32)]
                elif command == 'K':
                    start, end = (0, 120) if values[0] == 2 else ((0, self.col + 1) if values[0] == 1 else (self.col, 120))
                    self.cells[self.row][start:end] = [' '] * (end - start)
                continue
            if self.pending[0] == '\x1b':
                if len(self.pending) < 2:
                    break
                length = 3 if self.pending[1] in '()' else 2
                if len(self.pending) < length:
                    break
                self.pending = self.pending[length:]
                continue
            char, self.pending = self.pending[0], self.pending[1:]
            if char == '\r': self.col = 0
            elif char == '\n': self.row = min(31, self.row + 1)
            elif char == '\b': self.col = max(0, self.col - 1)
            elif char.isprintable():
                self.cells[self.row][self.col] = char
                self.col = min(119, self.col + 1)

    def text(self, row=None):
        return ''.join(self.cells[row]) if row is not None else '\n'.join(''.join(line) for line in self.cells)


class Terminal:
    def __init__(self, arguments, config):
        self.screen = Screen()
        self.master, slave = pty.openpty()
        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack('HHHH', 32, 120, 0, 0))
        env = dict(os.environ, TERM='xterm-256color', XDG_CONFIG_HOME=str(config))
        self.process = subprocess.Popen(['target/debug/mcp-tui', *arguments],
                                       stdin=slave, stdout=slave, stderr=slave, env=env)
        os.close(slave)

    def send(self, keys):
        os.write(self.master, keys)

    def wait(self, text, timeout=15, row=None):
        end = time.monotonic() + timeout
        while time.monotonic() < end:
            if select.select([self.master], [], [], 0.1)[0]:
                try:
                    self.screen.feed(os.read(self.master, 65536))
                except OSError:
                    break
                if text in self.screen.text(row):
                    return
            if self.process.poll() is not None:
                break
        raise AssertionError(f'Terminal did not show {text!r}; exit={self.process.poll()}; screen={self.screen.text()!r}')

    def close(self):
        try:
            if self.process.poll() is None:
                self.send(b'\x03')
                self.process.wait(timeout=5)
            assert self.process.returncode == 0
        finally:
            if self.process.poll() is None:
                self.process.terminate()
                self.process.wait(timeout=5)
            os.close(self.master)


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
        finally:
            app.close()
    finally:
        server.terminate()
        server.wait(timeout=5)
print('Terminal smoke passed: direct reads, Enter navigation, cached Back, write denial/confirmation, HTTP permissions and argument editing.')
