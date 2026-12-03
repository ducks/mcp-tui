#!/usr/bin/env python3
"""Record a synthetic, offline demo in asciicast v2 format; no account data."""
import json
import sys
import tempfile
import time
from pathlib import Path
from terminal_harness import Terminal

output=Path(sys.argv[1] if len(sys.argv)>1 else 'docs/demo.cast')
if output.exists():
    raise SystemExit(f'Refusing to overwrite {output}')
with tempfile.TemporaryDirectory() as config:
    app=Terminal(['--allow-stdio','--read-only','--allow-read','shelves',
                  '--allow-read','books','--allow-read','book','profiles','run',
                  'profiles/mock-library.toml'],config)
    def step(keys,expected,row=None):
        time.sleep(0.8)
        app.send(keys)
        app.wait(expected,row=row)
    try:
        app.wait('Navigation')
        step(b'\r','Systems')
        step(b'\r','Small Systems')
        step(b']','Async Patterns')
        step(b'[','Small Systems')
        step(b'/','Search server',3)
        step(b'network\r','Network Notes')
        step(b'R','Completed')
        step(b'\r','keyboard navigation')
        time.sleep(1.5)
        step(b'\x7f','Network Notes')
        time.sleep(0.8)
        header={'version':2,'width':120,'height':32,'title':'mcp-tui: browse, search, paginate, refresh, discuss',
                'env':{'TERM':'xterm-256color'},'idle_time_limit':2}
        with output.open('x') as f:
            f.write(json.dumps(header)+'\n')
            for event in app.recording:f.write(json.dumps(event)+'\n')
    finally:
        app.close()
print(f'Recorded synthetic demo: {output}')
