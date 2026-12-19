"""Verify portable contents, frontend asset names, and release checksums."""
from pathlib import Path
from zipfile import ZipFile
from hashlib import sha256
import json
from urllib.parse import unquote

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

manifest = json.loads((release / 'latest.json').read_text(encoding='utf8'))
assert manifest['version'] == version, 'latest.json version mismatch'
assert manifest['channel'] == ('beta' if '-' in version else 'stable'), 'latest.json channel mismatch'
assert manifest['notes'].strip(), 'latest.json notes should not be empty'
assets = manifest.get('assets', [])
assert assets, 'latest.json is missing per-mode assets'
asset_names = set()
for asset in assets:
    name = asset['name']
    artifact = release / name
    assert artifact.is_file(), 'latest.json references a missing file: ' + name
    digest = sha256(artifact.read_bytes()).hexdigest()
    assert digest == asset['sha256'] == sums.get(name), 'latest.json checksum mismatch: ' + name
    assert asset.get('size') == artifact.stat().st_size, 'latest.json size mismatch: ' + name
    expected_url = f'https://github.com/Utmotc/Veloce/releases/download/v{version}/{name}'
    assert asset['url'] == expected_url, asset['url']
    asset_names.add(name)
assert portable.name in asset_names, 'latest.json is missing the portable ZIP'
assert any(name.endswith('-setup.exe') for name in asset_names), 'latest.json is missing the installer'
primary_name = unquote(manifest['downloadUrl'].rsplit('/', 1)[-1])
assert primary_name in asset_names, 'latest.json downloadUrl does not match an asset'
assert manifest['sha256'] == sums[primary_name], 'latest.json primary sha256 mismatch'
assert all(name in sums for name in asset_names), 'SHA256SUMS.txt is missing manifest assets'
print('latest.json manifest passed:', len(assets), 'assets')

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
