#!/usr/bin/env python3
"""Drive the real terminal against local fixtures; no account or network writes."""
import fcntl
import os
import pty
import select
import struct
import subprocess
import termios
import time

master, slave = pty.openpty()
fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack('HHHH', 32, 120, 0, 0))
env = dict(os.environ, TERM='xterm-256color')
process = subprocess.Popen(['target/debug/mcp-tui', '--allow-stdio', '--read-only',
                            '--allow-read', 'shelves', '--allow-read', 'books',
                            'profiles', 'run', 'profiles/mock-library.toml'],
                           stdin=slave, stdout=slave, stderr=slave, env=env)
os.close(slave)

def wait_for(text, timeout=15):
    output = b''
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        if select.select([master], [], [], 0.1)[0]:
            try:
                output += os.read(master, 65536)
            except OSError:
                break
            if text.encode() in output:
                return
        if process.poll() is not None:
            break
    raise AssertionError(f'Terminal did not show {text!r}; exit={process.poll()}')

try:
    wait_for('Navigation')
    os.write(master, b'\rxy')
    wait_for('Systems')
    os.write(master, b'oxy')
    wait_for('Small Systems')
    # Contextual write is blocked by read-only policy, not trusted annotations.
    os.write(master, b'a')
    wait_for('Write a note (fixture only)')
    os.write(master, b'r')
    # Clear the JSON buffer, then submit a fixture-only note.
    os.write(master, b'\x15' + b'{"book":"b1","note":"fixture only"}\ry')
    wait_for('Read-only')
    os.write(master, b'\x03')
    process.wait(timeout=5)
    assert process.returncode == 0
    print('Terminal smoke passed: browse shelves, open books, deny contextual write, exit cleanly.')
finally:
    if process.poll() is None:
        process.terminate()
        process.wait(timeout=5)
    os.close(master)
