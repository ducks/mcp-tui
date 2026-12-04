#!/usr/bin/env python3
"""Edit nested arguments in a PTY and verify writes still require confirmation."""
import json
import tempfile
from pathlib import Path
from terminal_harness import Terminal

with tempfile.TemporaryDirectory() as directory:
    root=Path(directory)
    log=root/'calls'
    profile=root/'forms.toml'
    profile.write_text('[profile]\nname="Form fixture"\nversion=1\n[server]\ntransport="stdio"\ncommand="python3"\nargs='+json.dumps(['examples/mock_server.py','--call-log',str(log)])+'\n[[views]]\nid="note"\ntitle="Write note"\ntool="annotate"\nrenderer="raw"\narguments={book="b1",note="synthetic"}\n')
    app=Terminal(['--allow-stdio','profiles','run',str(profile)],root)
    try:
        app.wait('Navigation');app.send(b'\r');app.wait('Arguments',row=3)
        app.send(b'jj\r');app.wait('Arguments / options',row=3)
        app.send(b'\rx');app.wait('Arguments',row=3)
        app.send(b'jj\r');app.wait('Arguments / tags',row=3)
        app.send(b'a\r');app.wait('Edit',row=3)
        app.send(b'example\r');app.wait('example')
        app.send(b'x');app.wait('Arguments',row=3)
        assert not log.exists()
        app.send(b'x');app.wait('Approve this operation?',row=3)
        assert not log.exists()
        app.send(b'y');app.wait('"saved": true')
        assert '"public": true' in app.screen.text()
        assert '"example"' in app.screen.text()
        assert log.read_text()=='annotate\n'
    finally:
        app.close()
print('Structured forms smoke passed: nested object, array item, parent save and write confirmation.')
