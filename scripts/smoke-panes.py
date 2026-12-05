#!/usr/bin/env python3
"""Pane focus, hide/show and right-side layout retain cached data without calls."""
import tempfile
from pathlib import Path
from terminal_harness import Terminal

with tempfile.TemporaryDirectory() as directory:
    root=Path(directory);config=root/'mcp-tui';config.mkdir()
    (config/'config.toml').write_text('[layout]\nnavigation_width=35\nnavigation_side="right"\n')
    log=root/'calls'
    profile=root/'library.toml'
    profile.write_text(Path('profiles/mock-library.toml').read_text().replace('args = ["examples/mock_server.py"]',f'args = ["examples/mock_server.py", "--call-log", "{log}"]'))
    def calls():return log.read_text().splitlines() if log.exists() else []
    app=Terminal(['--read-only','--allow-stdio','--allow-read','shelves','--allow-read','books','profiles','run',str(profile)],root)
    try:
        app.wait('Navigation',row=3)
        assert app.screen.text(3).index('Navigation')>70
        app.send(b'\r');app.wait('Systems');assert calls()==['shelves']
        app.send(b'\t');app.wait('Tab Content');app.send(b'j');app.wait('Tab Content')
        assert 'Systems' in app.screen.text()
        assert calls()==['shelves']
        app.send(b'\x1b[Z');app.wait('Tab Panes')
        app.send(b'j\r');app.wait('Small Systems');assert calls()==['shelves','books']
        app.send(b'\x1bOS');app.wait('Small Systems')  # F4 hides navigation.
        assert 'Navigation' not in app.screen.text(3)
        assert calls()==['shelves','books']
        app.send(b'\x1bOS');app.wait('Navigation',row=3)
        assert 'Small Systems' in app.screen.text()
        assert calls()==['shelves','books']
    finally:app.close()
print('Pane smoke passed: right layout, independent selection, focus/hide without calls, cached results.')
