#!/usr/bin/env bash
# kinds: integration
# tests: list platforms, add engine, remove platform
# THE PLATFORMS ARE THE ESTATE INVENTORY'S (family invt): vcft keeps no
# registry of its own. In an estate whose store still holds the registry vcft
# kept before (`<store>/vcft/platforms.yaml`), vcft reads it as it stands and
# says so (VCFT1094W); its first change carries every row over into the
# estate's registry (`<store>/invt/platforms.yaml`, kind container, each row
# with its engine type) and notes the import; the old file is left as it was
# and no longer read. The rows of the other kind (vvft's VMs) stay.
. "$(dirname "${BASH_SOURCE[0]}")/common.sh"
store="$tmp/shared/estate"
mkdir -p "$store/vcft" "$store/invt"
export AO_ESTATE_STORE="$store" AO_NODE=nodea
cp "$here/fixtures/registry/vcft-platforms.yaml" "$store/vcft/platforms.yaml"
cp "$store/vcft/platforms.yaml" "$work/old.yaml"
# a VM platform vvft registered: never touched by vcft
printf 'platforms:\n- uri: proxmox://pve1.example.internal:8006\n  name: pve1\n  kind: vm\n  type: proxmox\n  source: vvft\nimported:\n  vvft:\n    at: t\n    by: aoadm\n    file: f\n    platforms: 1\n' > "$store/invt/platforms.yaml"

"$bin" list platforms --output json > "$work/list.json" 2> "$work/list.err"
grep -q 'VCFT1094W' "$work/list.err"
grep -q 'aoex invt import registry --from vcft' "$work/list.err"
test "$(jq -r '[.platforms[] | select(.uri == "kubernetes://kind-lab:16443" or .uri == "incus://incus-lab.example.internal:19110")] | length' "$work/list.json")" = 2

"$bin" add engine --engine podman://h1.example.internal --name h1 > "$work/add.txt" 2>&1
grep -q "podman://h1.example.internal" "$work/add.txt"
reg="$store/invt/platforms.yaml"
python3 - "$reg" <<'PY'
import sys, yaml
r = yaml.safe_load(open(sys.argv[1]))
by = {p["uri"]: p for p in r["platforms"]}
assert by["proxmox://pve1.example.internal:8006"]["kind"] == "vm", by
assert by["kubernetes://kind-lab:16443"]["engine"] == "orchestrator", by
assert by["incus://incus-lab.example.internal:19110"]["engine"] == "system", by
assert by["incus://incus-lab.example.internal:19110"]["reach"] == "nodea", by
assert by["podman://h1.example.internal"]["engine"] == "oci", by
assert all(p["kind"] == "container" for u, p in by.items() if not u.startswith("proxmox")), by
assert r["imported"]["vcft"]["how"] == "first change", r["imported"]
PY
cmp "$store/vcft/platforms.yaml" "$work/old.yaml"
"$bin" list platforms > "$work/again.txt" 2>&1
! grep -q 'VCFT1094W' "$work/again.txt" || exit 1
"$bin" remove platform --platform podman://h1.example.internal > "$work/remove.txt" 2>&1
grep -q "podman://h1.example.internal" "$work/remove.txt"
! grep -q 'uri: podman://h1.example.internal' "$reg" || exit 1
grep -q 'uri: proxmox://pve1.example.internal:8006' "$reg"
echo "inventory-registry: OK"
