"""Generate the static Veloce update manifest (latest.json) from release artifacts.

The manifest is uploaded as a release asset so the app can check for updates via
`/releases/latest/download/latest.json`, accelerated by the built-in GitHub mirrors,
without calling the rate-limited GitHub REST API.
"""
from __future__ import annotations

import argparse
import json
import re
from datetime import datetime, timezone
from hashlib import sha256
from pathlib import Path
from urllib.parse import quote

ROOT = Path(__file__).resolve().parents[1]
DEFAULT_REPO = "Utmotc/Veloce"


def parse_sums(path: Path) -> dict[str, str]:
    sums: dict[str, str] = {}
    if not path.exists():
        return sums
    for raw in path.read_text(encoding="utf-8-sig").splitlines():
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        parts = line.split(None, 1)
        if len(parts) != 2:
            continue
        digest, name = parts
        sums[name.strip().lstrip("*")] = digest.lower()
    return sums


def sha256_file(path: Path) -> str:
    digest = sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--version", default=None, help="Release version (defaults to package.json)")
    parser.add_argument("--dist-dir", default=str(ROOT / "dist-release"))
    parser.add_argument("--repo", default=DEFAULT_REPO)
    parser.add_argument("--notes-file", default=None)
    parser.add_argument("--channel", default=None, choices=["stable", "beta"])
    parser.add_argument("--out", default=None)
    args = parser.parse_args()

    version = args.version or json.loads((ROOT / "package.json").read_text(encoding="utf-8"))["version"]
    version = version.lstrip("v")
    dist = Path(args.dist_dir)
    out_path = Path(args.out) if args.out else dist / "latest.json"
    tag = f"v{version}"

    portable_name = f"Veloce-{version}-win64-portable.zip"
    installer_re = re.compile(rf"^Veloce_{re.escape(version)}_.*-setup\.exe$", re.IGNORECASE)
    artifacts = sorted(
        path
        for path in dist.iterdir()
        if path.is_file()
        and (path.name == portable_name or installer_re.match(path.name))
    )
    installers = [p for p in artifacts if installer_re.match(p.name)]
    portables = [p for p in artifacts if p.name == portable_name]
    if not installers:
        raise SystemExit(f"Missing installer for {version} in {dist}")
    if not portables:
        raise SystemExit(f"Missing portable ZIP {portable_name} in {dist}")

    sums = parse_sums(dist / "SHA256SUMS.txt")
    assets = []
    for artifact in artifacts:
        digest = sha256_file(artifact)
        listed = sums.get(artifact.name)
        if listed is not None and listed.lower() != digest:
            raise SystemExit(f"Checksum mismatch between SHA256SUMS.txt and {artifact.name}")
        entry = {
            "name": artifact.name,
            "url": f"https://github.com/{args.repo}/releases/download/{tag}/{quote(artifact.name)}",
            "sha256": digest,
            "size": artifact.stat().st_size,
        }
        sig_path = artifact.with_name(artifact.name + ".minisig")
        if sig_path.is_file():
            entry["minisig"] = sig_path.read_text(encoding="utf-8").strip()
        assets.append(entry)

    # Installer is the primary asset for generic/legacy clients; the `assets` array lets
    # newer clients select their matching installer or portable package.
    installer = next(a for a in assets if installer_re.match(a["name"]))

    notes_file = Path(args.notes_file) if args.notes_file else ROOT / "docs" / "release-notes" / f"v{version}.md"
    if notes_file.is_file():
        notes = notes_file.read_text(encoding="utf-8").strip()
    else:
        notes = f"Veloce v{version} 已发布，详见 GitHub Releases 更新说明。"

    channel = args.channel or ("beta" if "-" in version else "stable")
    manifest = {
        "version": version,
        "channel": channel,
        "notes": notes,
        "publishedAt": datetime.now(timezone.utc).replace(microsecond=0).isoformat().replace("+00:00", "Z"),
        "downloadUrl": installer["url"],
        "sha256": installer["sha256"],
        "minisig": installer.get("minisig"),
        "assets": assets,
    }
    out_path.write_text(json.dumps(manifest, ensure_ascii=False, indent=2) + "\n", encoding="utf-8", newline="\n")
    print(f"latest.json ready: {out_path} ({len(assets)} assets, version {version})")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())