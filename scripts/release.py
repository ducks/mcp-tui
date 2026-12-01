#!/usr/bin/env python3
"""Check/build/tag locally; never push or deploy."""
import datetime
import pathlib
import subprocess
import tomllib

def git(*args):
    return subprocess.check_output(['git', *args], text=True).strip()

if git('status', '--porcelain') or git('branch', '--show-current') != 'main':
    raise SystemExit('Release from clean, reviewed main.')
version = tomllib.loads(pathlib.Path('Cargo.toml').read_text())['package']['version']
today = datetime.datetime.now(datetime.timezone.utc).strftime('%Y%m%d')
if not version.startswith(today + '.0.'):
    raise SystemExit(f'Use DateVer {today}.0.N in Cargo, lock and Nix.')
if f'version = "{version}";' not in pathlib.Path('flake.nix').read_text():
    raise SystemExit('Nix package version differs from Cargo.')
lock = tomllib.loads(pathlib.Path('Cargo.lock').read_text())
if not any(p['name'] == 'mcp-tui' and p['version'] == version for p in lock['package']):
    raise SystemExit('Cargo.lock version differs from Cargo.')
subprocess.run(['make', 'check'], check=True)
subprocess.run(['make', 'build'], check=True)
subprocess.run(['git', 'tag', '-a', f'v{version}', '-m', f'mcp-tui {version}'], check=True)
print(f'Created local v{version}; nothing published.')
