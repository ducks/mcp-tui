#!/usr/bin/env python3
"""Exercise elapsed feedback, correlated progress, cancellation and closure in a PTY."""
import tempfile
from pathlib import Path
from terminal_harness import Terminal

with tempfile.TemporaryDirectory() as directory:
    root = Path(directory)
    profile = root / 'feedback.toml'
    source = Path('profiles/mock-library.toml').read_text()
    profile.write_text(source.replace('args = ["examples/mock_server.py"]',
        'args = ["examples/mock_server.py", "--feedback", "--disconnect-after-call"]'))
    app = Terminal(['--read-only', '--allow-stdio', '--allow-read', 'shelves', 'profiles', 'run', str(profile)], root)
    try:
        app.wait('Navigation')
        app.send(b'\r')
        app.wait('Server progress: 1/2 Fixture working')
        assert 'WRONG REQUEST' not in app.screen.text()
        assert 'Waiting' in app.screen.text()
        app.wait('Disconnected')
        assert 'Systems' in app.screen.text()  # Results survive connection closure.
    finally:
        app.close()
    profile.write_text(source.replace('args = ["examples/mock_server.py"]',
        'args = ["examples/mock_server.py", "--feedback"]'))
    app = Terminal(['--read-only', '--allow-stdio', '--allow-read', 'shelves', 'profiles', 'run', str(profile)], root)
    try:
        app.wait('Navigation'); app.send(b'\r'); app.wait('Server progress: 1/2')
        app.send(b'\x1b'); app.wait('Cancelled locally')
        assert 'Arguments' in app.screen.text()
    finally:
        app.close()
print('Feedback smoke passed: elapsed time, matched progress, cached results after closure, cancellation.')
