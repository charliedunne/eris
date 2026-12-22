#!/usr/bin/env python3
"""Release artifact hashing + signing-status tracking (eris, task 11.5).

Hashes every release artifact in the dist directory (SHA-256), writes a
`.sha256` file next to each artifact, and maintains a `signing_status.json`
manifest recording the signing status of every artifact.

Signing status is tracked honestly: without a configured signing key the
artifacts are marked `signed: false` with a reason — never claimed as
signed.

Usage: scripts/hash_artifacts.py [--dist dist]
"""

import argparse
import hashlib
import json
import sys
from pathlib import Path


def sha256_of(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--dist", type=Path, default=Path("dist"), help="artifact directory")
    args = parser.parse_args()

    dist = args.dist
    if not dist.exists():
        print(f"FAIL: dist directory not found: {dist}")
        return 1

    artifacts = sorted(
        p for p in dist.iterdir() if p.is_file() and not p.name.endswith((".sha256", ".json"))
    )
    if not artifacts:
        print("FAIL: no release artifacts found in dist/")
        return 1

    # Signing status: honest tracking (no signing key in the baseline).
    signing_status = {
        "signing_key_configured": False,
        "reason": "no signing key configured; artifacts are unsigned",
        "artifacts": {},
    }

    for artifact in artifacts:
        digest = sha256_of(artifact)
        hash_file = dist / f"{artifact.name}.sha256"
        hash_file.write_text(f"{digest}  {artifact.name}\n", encoding="utf-8")
        signing_status["artifacts"][artifact.name] = {
            "sha256": digest,
            "signed": False,
            "reason": "no signing key configured",
        }
        print(f"hashed {artifact.name} -> {hash_file.name} ({digest[:16]}...)")

    manifest = dist / "signing_status.json"
    manifest.write_text(json.dumps(signing_status, indent=2) + "\n", encoding="utf-8")
    print(f"signing status: {manifest} ({len(artifacts)} artifact(s), all unsigned)")
    return 0


if __name__ == "__main__":
    sys.exit(main())