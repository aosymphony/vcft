#!/usr/bin/env bash
# THE IMAGE SCANS: without a vulnerability database an image is NOT SCANNED
# (exit 1), and neither is one in which the scanner knows no package. A scan
# says how many vulnerabilities and the database's date, is kept and listed.
# A rule refuses (warns of) an image that is not scanned, whose database is too
# old, or that has a vulnerability from its severity on. The scanner is the
# stand-in engine's `run` (fixtures/podman-stand-in.sh).
. "$(dirname "${BASH_SOURCE[0]}")/common.sh"
img=docker.io/library/ubuntu:24.04
scanned() { printf '{"Trivy":{"Version":"0.76.2"},"Metadata":{"OS":{"Family":"ubuntu","Name":"24.04"}},"Results":[{"Packages":[{},{}],"Vulnerabilities":[%s]}]}' "$1" > "$STUB_DIR/scan.json"; }
v() { printf '{"VulnerabilityID":"CVE-2026-%s","Severity":"%s","PkgName":"libx","InstalledVersion":"1","FixedVersion":"2","Title":"a hole"}' "$1" "$2"; }
"$bin" run container --container web --image "$img" > /dev/null 2>&1
rc=0; "$bin" list scans > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 0; grep -q 'no image is scanned' "$work/o.txt"
rc=0; "$bin" show scan --image "$img" > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 1; grep -q 'it is not scanned' "$work/o.txt"

# no database; nothing the scanner knows: not scanned, and nothing kept
touch "$STUB_DIR/no-database"; scanned ''
rc=0; "$bin" scan image --image "$img" > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 1; grep -q 'NOT SCANNED: there is no vulnerability database' "$work/o.txt"
rm "$STUB_DIR/no-database"; echo '{"Results":[]}' > "$STUB_DIR/scan.json"
rc=0; "$bin" scan image --image "$img" > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 1; grep -q 'no package it knows' "$work/o.txt"
rc=0; "$bin" list scans > "$work/o.txt" 2>&1 || rc=$?
grep -q 'no image is scanned' "$work/o.txt"

# a rule: not scanned = refused; the open edition warns and starts (no=0)
rc=0; "$bin" create image-rule --image docker.io --unsigned allow --vulnerable refuse > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 0
no=1; if grep -q 'this open source build warns' "$work/o.txt"; then no=0; fi
test "$no" = "${IMAGE_RULES_REFUSE:-$no}"
rc=0; "$bin" restart container --container web > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = "$no"; grep -q 'it is not scanned' "$work/o.txt"

# a dry run scans nothing
rc=0; "$bin" scan image --image "$img" --dry-run true > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 0; grep -q 'DRY RUN' "$work/o.txt"
# scanned: high only, the rule's limit is critical
scanned "$(v 1 HIGH)"
rc=0; "$bin" scan image --image "$img" --output json > "$work/o.json" 2> "$work/o.txt" || rc=$?
test "$rc" = 0
jq -e '.counts.high == 1 and .packages == 2 and (.database | startswith("20")) and .findings[0].fixed == "2"' "$work/o.json" > /dev/null
rc=0; "$bin" restart container --container web > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 0
# from high on: refused; warn: started
rc=0; "$bin" create image-rule --image docker.io --unsigned allow --vulnerable refuse --severity high > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 0
rc=0; "$bin" restart container --container web > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = "$no"; grep -q 'known vulnerabilities: 1 high' "$work/o.txt"
rc=0; "$bin" create image-rule --image docker.io --unsigned allow --vulnerable warn --severity high > "$work/o.txt" 2>&1 || rc=$?
rc=0; "$bin" restart container --container web > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 0; grep -q VCFT1096W "$work/o.txt"

# a clean image, with an old database: refused by its age; the update's failure is said
rc=0; "$bin" create image-rule --image docker.io --unsigned allow --vulnerable refuse > "$work/o.txt" 2>&1 || rc=$?
scanned ''; echo 2026-01-01T00:00:00Z > "$STUB_DIR/database-date"
rc=0; "$bin" scan images > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 0; grep -q 'no known vulnerability in 2 package(s); database of 2026-01-01' "$work/o.txt"
touch "$STUB_DIR/no-database"
rc=0; "$bin" scan image --image "$img" > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 0; grep -q VCFT1101W "$work/o.txt"
rc=0; "$bin" show scan --image "$img" > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 0; grep -q 'no known vulnerability' "$work/o.txt"
rc=0; "$bin" restart container --container web > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = "$no"; grep -q 'its scan is older than 7d' "$work/o.txt"
rc=0; "$bin" create image-rule --image docker.io --severity worst > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 1

rc=0; "$bin" show sbom --image "$img" > "$work/o.txt" 2>&1 || rc=$?
if [ "$no" = 0 ]; then test "$rc" = 1; grep -q 'closed source' "$work/o.txt"; else test "$rc" = 0; jq -e --arg i "$img" '.metadata.component.name == $i' "$work/o.txt" > /dev/null; fi
if find "$AO_DATA" -name 'image-*.tar' | grep .; then echo 'an archive was left' >&2; exit 1; fi
rc=0; "$bin" show scan --image docker.io/library/not-here:1 > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 1
