#!/usr/bin/env bash
# Test runner for the fail-closed model verification gate
# (scripts/verify_models.py). Asserts the gate FAILS on tampered,
# unregistered, provenance-less, or unlicensed models and PASSES with
# valid models. Run: bash scripts/tests/test_verify_models.sh
set -u
cd "$(dirname "$0")/../.."
REPO_ROOT="$PWD"
PY=python3
SCRIPT="scripts/verify_models.py"
FIXTURES="scripts/tests/fixtures"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

pass=0
fail=0

check() {
    local desc="$1" expected="$2" actual="$3"
    if [ "$expected" = "$actual" ]; then
        echo "ok   - $desc"
        pass=$((pass + 1))
    else
        echo "FAIL - $desc (expected exit $expected, got $actual)"
        fail=$((fail + 1))
    fi
}

# 1. Valid registry passes (no weights dir).
$PY "$SCRIPT" --registry "$FIXTURES/valid_registry.json" >/dev/null 2>&1
check "valid registry passes" 0 $?

# 2. Empty declared registry passes (baseline: no bundled models).
$PY "$SCRIPT" --registry models/declared.json >/dev/null 2>&1
check "empty declared registry passes" 0 $?

# 3. Unlicensed model fails.
$PY "$SCRIPT" --registry "$FIXTURES/no_license_registry.json" >/dev/null 2>&1
check "unlicensed model blocked" 1 $?

# 4. Provenance-less model fails.
$PY "$SCRIPT" --registry "$FIXTURES/no_provenance_registry.json" >/dev/null 2>&1
check "provenance-less model blocked" 1 $?

# 5. Tampered weights (hash mismatch) fail.
mkdir -p "$TMP/weights"
printf 'tampered weights content' > "$TMP/weights/kimberleyjsn.onnx"
$PY "$SCRIPT" --registry "$FIXTURES/valid_registry.json" --weights-dir "$TMP/weights" >/dev/null 2>&1
check "tampered weights blocked" 1 $?

# 6. Correct weights pass.
mkdir -p "$TMP/ok"
printf 'tampered weights content' > "$TMP/ok/kimberleyjsn.onnx"
TMP_OK_DIR="$TMP/ok" python3 - <<'EOF'
import hashlib, json, os, pathlib
rec = json.loads(pathlib.Path("scripts/tests/fixtures/valid_registry.json").read_text())
digest = hashlib.sha256(b"tampered weights content").hexdigest()
rec[0]["sha256"] = digest
pathlib.Path(os.environ["TMP_OK_DIR"], "registry_ok.json").write_text(json.dumps(rec))
EOF
$PY "$SCRIPT" --registry "$TMP/ok/registry_ok.json" --weights-dir "$TMP/ok" >/dev/null 2>&1
check "matching weights pass" 0 $?

# 7. Unregistered weights fail.
mkdir -p "$TMP/extra"
printf 'sneaky' > "$TMP/extra/sneaky.onnx"
$PY "$SCRIPT" --registry "$FIXTURES/valid_registry.json" --weights-dir "$TMP/extra" >/dev/null 2>&1
check "unregistered weights blocked" 1 $?

echo
echo "verify_models gate tests: $pass passed, $fail failed"
[ "$fail" -eq 0 ]