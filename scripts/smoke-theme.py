#!/usr/bin/env python3
"""Verify external appearance config reaches the terminal before a synthetic demo."""
import os
import subprocess
import tempfile
from pathlib import Path
from terminal_harness import Terminal

os.environ.pop('NO_COLOR',None)
os.environ['COLORTERM']='truecolor'
with tempfile.TemporaryDirectory() as directory:
    root=Path(directory)
    config=root/'mcp-tui';config.mkdir()
    settings=config/'config.toml'
    settings.write_text(Path('examples/config.toml').read_text())
    app=Terminal(['--read-only','--allow-stdio','--allow-read','shelves','profiles','run','profiles/mock-library.toml'],root)
    try:
        app.wait('Navigation')
        assert '╭' in app.screen.text()
        output=''.join(event[2] for event in app.recording)
        assert '48;2;16;20;28' in output
        assert '38;2;147;197;253' in output
        app.send(b'\r');app.wait('Systems')
    finally:app.close()
    startup=root/'started'
    settings.write_text('[theme]\naccent="invalid"\n')
    result=subprocess.run(['target/debug/mcp-tui','--allow-stdio','connect','--stdio','python3','--','examples/mock_server.py','--startup-log',str(startup)],env=dict(os.environ,XDG_CONFIG_HOME=str(root)),capture_output=True,text=True)
    assert result.returncode != 0
    assert 'Invalid settings' in result.stderr
    assert not startup.exists()
print('Theme smoke passed: external colors/borders, normal navigation, invalid config blocks startup.')
