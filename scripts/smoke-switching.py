#!/usr/bin/env python3
"""Switch real terminal connections without leaking grants, data or launch consent."""
import json
import subprocess
import tempfile
from pathlib import Path
from terminal_harness import Terminal

with tempfile.TemporaryDirectory() as directory:
    root=Path(directory);cfg=root/'mcp-tui';profiles=cfg/'profiles';profiles.mkdir(parents=True)
    log=root/'calls';startup=root/'startup'
    def calls():return log.read_text().splitlines() if log.exists() else []
    servers=[]
    try:
        urls=[]
        for domain in ('weather','library'):
            server=subprocess.Popen(['python3','examples/mock_server.py','--http','0','--domain',domain,'--call-log',str(log)],stdout=subprocess.PIPE,text=True)
            servers.append(server);port=server.stdout.readline().strip();assert port.isdigit();urls.append(f'http://127.0.0.1:{port}/mcp')
        library=Path('profiles/mock-library.toml').read_text()
        start=library.index('[server]');end=library.index('[[views]]')
        (profiles/'01-library.toml').write_text(library[:start]+f'[server]\ntransport="http"\nurl="{urls[1]}"\n\n'+library[end:])
        weather=profiles/'02-weather.toml'
        weather.write_text(f'[profile]\nname="Weather"\nversion=1\n[server]\ntransport="http"\nurl="{urls[0]}"\n[[views]]\nid="forecast"\ntitle="Forecast"\ntool="forecast"\nrenderer="detail"\nextract="/structuredContent"\n')
        local=library.replace('name = "Library fixture"','name = "Local fixture"').replace('args = ["examples/mock_server.py"]','args = '+json.dumps(['examples/mock_server.py','--call-log',str(log),'--startup-log',str(startup)]))
        (profiles/'03-local.toml').write_text(local)
        (cfg/'permissions.toml').write_text(f'version=1\n[[servers]]\nurl="{urls[0]}"\napproved_reads=["forecast"]\n[[servers]]\nurl="{urls[1]}"\napproved_reads=["shelves","books"]\n')
        app=Terminal(['--read-only','--allow-read','annotate','profiles','run',str(weather)],root)
        try:
            app.wait('Navigation');app.send(b'\r');app.wait('Portland');assert calls()==['forecast']
            app.send(b'\x1b[17~');app.wait('Profiles',row=3);app.send(b'\r');app.wait('Connected to selected profile')
            assert calls()==['forecast'];assert 'Portland' not in app.screen.text()
            app.send(b'\r');app.wait('Systems');app.send(b'\r');app.wait('Small Systems')
            app.send(b'a');app.wait('Write a note (fixture only)');app.send(b'r')
            app.send(b'\x15{"book":"b1","note":"test"}\r');app.wait('Read-only')
            assert 'annotate' not in calls()  # Initial CLI grant did not follow us.
            app.send(b'\x1b');app.wait('Arguments',row=3);app.send(b'\x1b');app.wait('Browse',row=3)
            app.send(b'\x1b[17~');app.wait('Profiles',row=3);app.send(b'jj\r');app.wait('Approve local server launch?',row=3)
            assert not startup.exists();app.send(b'n');app.wait('Small Systems');assert not startup.exists()
            app.send(b'\x1b[17~');app.wait('Profiles',row=3);app.send(b'jj\r');app.wait('Approve local server launch?',row=3)
            app.send(b'y');app.wait('Connected to selected profile');assert startup.read_text()=='started\n'
            assert calls()==['forecast','shelves','books']
        finally:app.close()
    finally:
        for server in servers:
            server.terminate();server.wait(timeout=5)
print('Profile switching smoke passed: fresh grants, cleared history, explicit stdio approval, no automatic tool calls.')
