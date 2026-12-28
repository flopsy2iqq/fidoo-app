#!/bin/sh
# Builds this version of the app and a later one, and lets the first replace itself with the second.
# usage: update.sh <a new folder for all of it>
set -eu
mkdir "$1"
work=$(cd "$1" && pwd)
# On Windows python3 may be nothing but an advertisement for the shop.
python=python3
$python -c "" 2>/dev/null || python=python
own=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
case "$(uname)" in
  Linux) end= name=fidoo-app-linux-x64 ;;
  *) end=.exe name=fidoo-app-windows-x64.exe ;;
esac
export FIDOO_PAGE=http://127.0.0.1:8123 CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target/update}"

git archive HEAD | (mkdir "$work/source" && tar -xf - -C "$work/source")
cd "$work/source"
mkdir "$work/page" "$work/app"
# Both versions end up under one name, and without this cargo takes the one from an earlier run for new.
touch src/main.rs
cargo build -q --locked
cp "$CARGO_TARGET_DIR/debug/fidoo$end" "$work/app/my fidoo$end"
sed -i.before "s/^version = \"$own\"/version = \"9.9.9\"/" Cargo.toml
touch src/main.rs
cargo build -q
cp "$CARGO_TARGET_DIR/debug/fidoo$end" "$work/page/$name"
(cd "$work/page" && sha256sum "$name" > SHA256SUMS.txt)
cd "$work"

$python "$OLDPWD/.github/page.py" "$work/page" 9.9.9 8123 &
server=$!
trap 'kill $server' EXIT
for n in 1 2 3 4 5 6 7 8 9 10; do
  $python -c "import socket; socket.create_connection(('127.0.0.1', 8123), 1)" 2>/dev/null && break
  sleep 1
done
app="$work/app/my fidoo$end"
is() { found=$("$app" "$1"); echo "$1: $found"; [ "$found" = "$2" ]; }

is --version "$own"
# With another checksum nothing may change.
cp page/SHA256SUMS.txt right.txt
sed "s/^......../00000000/" right.txt > page/SHA256SUMS.txt
if "$app" --update; then echo "a wrong checksum went through"; exit 1; fi
is --version "$own"
cp right.txt page/SHA256SUMS.txt
is --update "updated to 9.9.9"
is --version 9.9.9
is --update "9.9.9 is the latest version"
ls -l app
