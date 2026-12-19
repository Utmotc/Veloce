"""Verify portable contents, frontend asset names, and release checksums."""
from pathlib import Path
from zipfile import ZipFile
from hashlib import sha256
import json

root = Path(__file__).resolve().parents[1]
version = json.loads((root / 'package.json').read_text(encoding='utf8'))['version']
release = root / 'dist-release'
portable = release / f'Veloce-{version}-win64-portable.zip'
sums = {}
for line in (release / 'SHA256SUMS.txt').read_text(encoding='utf-8-sig').splitlines():
    if line.strip():
        digest, name = line.split('  ', 1)
        sums[name] = digest
installers = list(release.glob(f'*_{version}_*-setup.exe'))
assert installers, 'Missing current NSIS installer'
for artifact in [portable, *installers]:
    assert sha256(artifact.read_bytes()).hexdigest() == sums[artifact.name], artifact.name
    print(artifact.name, artifact.stat().st_size, 'bytes, checksum OK')
with ZipFile(portable) as archive:
    assert archive.testzip() is None
    files = {name.replace(chr(92), '/'): name for name in archive.namelist()}
    for name in ('portable.flag', 'veloce-cli.exe', 'Veloce.exe', 'extensions/browser/manifest.json',
                 'extensions/resolvers/github-release/manifest.json'):
        assert name in files, name
    assert not any(name.startswith('data/') or name.endswith(('.db', '.key')) for name in files)
    binary = archive.read(files['Veloce.exe'])
    assert binary[:2] == b'MZ'
    for extension in ('css', 'js'):
        matches = list((root / 'dist' / 'assets').glob('index-*.' + extension))
        assert len(matches) == 1
        assert matches[0].name.encode() in binary, 'Desktop package lacks latest ' + matches[0].name
        print('Embedded:', matches[0].name)
    print('Portable archive passed')
