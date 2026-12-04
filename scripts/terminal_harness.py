"""PTY screen and recording helpers for synthetic demos/tests only."""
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
        self.started=time.monotonic()
        self.recording=[]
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
                    chunk=os.read(self.master, 65536)
                    self.recording.append([round(time.monotonic()-self.started,4),"o",chunk.decode("utf-8",errors="replace")])
                    self.screen.feed(chunk)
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

