#!/usr/bin/env bash
# A stack from a compose file: previewed, brought up in the order of what
# waits for what, left alone when nothing changed; a changed service made
# again alone; a definition that does not come up taken back; rolled back;
# taken down with its definition kept, deleted only then or with --force. A
# key vcft does not carry over is refused by name, a variable's value is
# never shown.
. "$(dirname "${BASH_SOURCE[0]}")/common.sh"
command -v jq > /dev/null || { echo "SKIP: jq is needed"; exit 77; }
e="podman:///user"; t="$e/stack/shop"; mkdir -p shop
cat > shop/compose.yaml <<'Y'
services:
  web:
    image: docker.io/library/nginx:${TAG}
    ports: ["8080:80"]
    environment: {PASSWORD: "${PW}"}
    depends_on: [db]
  db: {image: docker.io/library/postgres:17, volumes: ["data:/var/lib/postgresql"]}
volumes: {data: {}}
Y
printf 'TAG=1.27\nPW=hush-hush\n' > shop/.env
creates() { grep -c '^create|' <<<"$(calls)" || true; }
"$bin" apply stack --source shop --engine "$e" --dry-run true > "$work/dry.txt" 2>&1
grep -q 'would run: [^ ]* create --name=shop-web-1' "$work/dry.txt"
test "$(creates)" = 0
"$bin" apply stack --source shop --engine "$e" > "$work/up.txt" 2>&1
grep -q 'down → up — db started, web started' "$work/up.txt"
test "$(cstate shop-db-1) $(cstate shop-web-1)" = "running running"
test -e "$STUB_DIR/v.shop_data"
n="$(creates)"
"$bin" apply stack --source shop --engine "$e" > "$work/again.txt" 2>&1
grep -q 'db unchanged, web unchanged' "$work/again.txt"
test "$(creates)" = "$n"
sed -i s/1.27/1.28/ shop/.env
"$bin" apply stack --source shop --engine "$e" > "$work/changed.txt" 2>&1
grep -q 'db unchanged, web updated' "$work/changed.txt"
test "$(cat "$STUB_DIR/img.shop-web-1")" = docker.io/library/nginx:1.28
test "$(creates)" = $((n + 1))

# a variable's value alone changes: made again, and back
sed -i s/hush-hush/hush-again/ shop/.env
"$bin" apply stack --source shop --engine "$e" > "$work/value.txt" 2>&1
grep -q 'db unchanged, web updated' "$work/value.txt"

sed -i 's/8080:80/8081:80/' shop/compose.yaml
echo "cannot listen on the TCP port: address already in use" > "$STUB_DIR/fail.create"
rc=0; "$bin" apply stack --source shop --engine "$e" > "$work/broken.txt" 2>&1 || rc=$?
rm "$STUB_DIR/fail.create"
test "$rc" = 1
grep -q 'already in use; the former definition is back' "$work/broken.txt"
"$bin" rollback stack --stack "$t" > "$work/back.txt" 2>&1
grep -q 'db unchanged, web updated' "$work/back.txt"
grep -qx PASSWORD=hush-hush "$STUB_DIR/e.shop-web-1"
"$bin" update stack --stack "$t" > "$work/update.txt" 2>&1
grep -q 'db unchanged' "$work/update.txt"

container other-app-1 running com.docker.compose.project=other
"$bin" list stacks --engine "$e" --output json > "$work/list.json" 2> /dev/null
test "$(jq -r '.stacks[] | "\(.name)|\(.kind)|\(.by)|\(.state)"' "$work/list.json" | sort | paste -sd' ')" = 'other|compose|others|1/1 running shop|compose|vcft|2/2 running'
"$bin" show stack --stack "$t" --output json > "$work/show.json" 2> /dev/null
test "$(jq -r '.services[] | select(.name == "web") | .variables[0]' "$work/show.json")" = PASSWORD
! grep -rq hush- "$work" "$STUB_DIR/calls" || exit 1
test "$(find "$AO_DATA/vcft/stacks" -name current.json -printf %m)" = 600
rc=0; "$bin" update stack --stack "$e/stack/other" > "$work/other.txt" 2>&1 || rc=$?
test "$rc" = 1

rc=0; "$bin" delete stack --stack "$t" > "$work/delete-up.txt" 2>&1 || rc=$?
test "$rc" = 1
"$bin" stop stack --stack "$t" > "$work/down.txt" 2>&1
test ! -e "$STUB_DIR/c.shop-web-1"; test -e "$STUB_DIR/v.shop_data"
"$bin" delete stack --stack "$t" > "$work/delete.txt" 2>&1
test ! -e "$STUB_DIR/v.shop_data"
printf 'services: {a: {image: x, gpus: all}}\n' > shop/compose.yaml
rc=0; "$bin" apply stack --source shop > "$work/key.txt" 2>&1 || rc=$?
test "$rc" = 1
grep -q 'services.a.gpus is not carried over' "$work/key.txt"

# a container of a service's name that somebody else made: left as it is, whatever the stack does
printf 'services:\n  web: {image: docker.io/library/nginx:1.27}\n  db: {image: docker.io/library/postgres:17}\n' > shop/compose.yaml
container shop-db-1 running com.docker.compose.project=payroll
rc=0; "$bin" apply stack --source shop --engine "$e" > "$work/foreign.txt" 2>&1 || rc=$?
test "$rc" = 1; grep -q "shop-db-1 is there that is not this stack's" "$work/foreign.txt"
test "$(cstate shop-db-1)" = running; test ! -e "$STUB_DIR/c.shop-web-1"
rm "$STUB_DIR/c.shop-db-1" "$STUB_DIR/l.shop-db-1"
"$bin" apply stack --source shop --engine "$e" > /dev/null 2>&1
# it takes the name while the stack is up: stop and delete leave it
container shop-db-1 running com.docker.compose.project=payroll
"$bin" stop stack --stack "$t" > "$work/stop-foreign.txt" 2>&1
test "$(cstate shop-db-1)" = running; test ! -e "$STUB_DIR/c.shop-web-1"
"$bin" delete stack --stack "$t" --force true > /dev/null 2>&1
test "$(cstate shop-db-1)" = running
# what does not go is said: a volume the engine keeps is no deleted stack
printf 'services:\n  web: {image: docker.io/library/nginx:1.27, volumes: ["data:/d"]}\nvolumes: {data: {}}\n' > shop/compose.yaml
"$bin" apply stack --source shop --engine "$e" > /dev/null 2>&1
"$bin" stop stack --stack "$t" > /dev/null 2>&1
echo "permission denied" > "$STUB_DIR/fail.volume@shop_data"
rc=0; "$bin" delete stack --stack "$t" > "$work/stays.txt" 2>&1 || rc=$?
test "$rc" = 1; test -e "$STUB_DIR/v.shop_data"
rm "$STUB_DIR/fail.volume@shop_data"
"$bin" delete stack --stack "$t" > /dev/null 2>&1
test ! -e "$STUB_DIR/v.shop_data"
