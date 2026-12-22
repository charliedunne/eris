#!/usr/bin/env python3
"""Fail-closed model verification gate (eris).

Validates the declared model registry and any weights present, and
FAILS (exit 1) on any of:

  * unregistered model      — a weights file not declared in the registry
  * incorrect hash          — a declared weights file whose SHA-256 does
                              not match the registry record
  * no provenance           — a record missing required provenance fields
  * no license              — a record with empty/unknown code or weights
                              license terms

Exits 0 only when every check passes. Used as a CI gate step
(.github/workflows/ci.yml) and by scripts/tests/test_verify_models.sh.

Registry format: a JSON array of model records with the fields
id, name, origin, version, code_license, weights_license, author,
sha256, filename (mirrors eris_models::registry::ModelRecord).
"""

import argparse
import hashlib
import json
import sys
from pathlib import Path

REQUIRED_PROVENANCE = ["id", "name", "origin", "version", "code_license", "author"]


def sha256_of(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def is_hex64(value: str) -> bool:
    return len(value) == 64 and all(c in "0123456789abcdefABCDEF" for c in value)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--registry",
        type=Path,
        default=Path("models/declared.json"),
        help="declared model registry JSON (array of records)",
    )
    parser.add_argument(
        "--weights-dir",
        type=Path,
        default=None,
        help="directory of weights files to verify against the registry",
    )
    args = parser.parse_args()

    violations: list[str] = []

    # 1. The registry itself must parse.
    if not args.registry.exists():
        print(f"FAIL: declared registry not found: {args.registry}")
        return 1
    try:
        records = json.loads(args.registry.read_text(encoding="utf-8"))
    except json.JSONDecodeError as e:
        print(f"FAIL: registry is not valid JSON: {e}")
        return 1
    if not isinstance(records, list):
        print("FAIL: registry must be a JSON array of model records")
        return 1

    declared_files: set[str] = set()

    # 2. Per-record checks (provenance, hash shape, licenses).
    for i, rec in enumerate(records):
        where = f"record[{i}]"
        if not isinstance(rec, dict):
            violations.append(f"{where}: not an object")
            continue
        rec_id = rec.get("id", f"<index {i}>")
        where = f"record '{rec_id}'"

        # Provenance (fail-closed: missing fields block the build).
        for field in REQUIRED_PROVENANCE:
            value = rec.get(field, "")
            if not isinstance(value, str) or not value.strip():
                violations.append(f"{where}: missing provenance field '{field}'")

        # License terms must be stated (no license -> blocked).
        for field in ("code_license", "weights_license"):
            value = rec.get(field, "")
            if not isinstance(value, str) or not value.strip():
                violations.append(f"{where}: '{field}' is empty (no license)")

        # Hash shape.
        sha = rec.get("sha256", "")
        if not isinstance(sha, str) or not is_hex64(sha):
            violations.append(f"{where}: sha256 is malformed (expected 64 hex chars)")

        # Filename must be a simple name.
        filename = rec.get("filename", "")
        if not isinstance(filename, str) or not filename.strip() or "/" in filename or "\\" in filename:
            violations.append(f"{where}: filename must be a simple name")
        else:
            declared_files.add(filename)

    # 3. Weights checks (when a weights dir is given).
    if args.weights_dir is not None and args.weights_dir.exists():
        for weights in sorted(args.weights_dir.iterdir()):
            if not weights.is_file() or not weights.name.endswith((".onnx", ".pt", ".pth", ".bin")):
                continue
            # Unregistered model present in the build context.
            if weights.name not in declared_files:
                violations.append(
                    f"weights '{weights.name}': UNREGISTERED model (not in the declared registry)"
                )
                continue
            # Incorrect hash.
            for rec in records:
                if isinstance(rec, dict) and rec.get("filename") == weights.name:
                    actual = sha256_of(weights)
                    expected = rec.get("sha256", "")
                    if actual != expected:
                        violations.append(
                            f"weights '{weights.name}': INCORRECT HASH "
                            f"(expected {expected}, got {actual})"
                        )
                    break

    # Report.
    if violations:
        print(f"FAIL: {len(violations)} violation(s) — the build is blocked:")
        for v in violations:
            print(f"  - {v}")
        return 1

    print(f"OK: {len(records)} declared record(s) verified; no violations.")
    return 0


if __name__ == "__main__":
    sys.exit(main())