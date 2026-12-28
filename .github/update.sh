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
  Linux)
    end= name=fidoo-app-linux-x64
    # Debug information lies in the file itself here and makes it larger than the app is ready to load.
    export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_DEV_STRIP=symbols CARGO_PROFILE_DEV_OPT_LEVEL=1
    ;;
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
cp "$CARGO_TARGET_DIR/debug/fidoo$end" "$work/first"
sed -i.before "s/^version = \"$own\"/version = \"9.9.9\"/" Cargo.toml
touch src/main.rs
cargo build -q
cp "$CARGO_TARGET_DIR/debug/fidoo$end" "$work/page/$name"
(cd "$work/page" && sha256sum "$name" > SHA256SUMS.txt && ls -l)
cd "$work"

$python "$OLDPWD/.github/page.py" "$work/page" 9.9.9 8123 &
server=$!
trap 'kill $server' EXIT
for n in 1 2 3 4 5 6 7 8 9 10; do
  $python -c "import socket; socket.create_connection(('127.0.0.1', 8123), 1)" 2>/dev/null && break
  sleep 1
done
app="$work/app/my fidoo$end"
is() { found=$("$app" "$1") || true; echo "$1: $found"; [ "$found" = "$2" ]; }

is --version "$own"
# With another checksum nothing may change.
cp page/SHA256SUMS.txt right.txt
sed "s/^......../00000000/" right.txt > page/SHA256SUMS.txt
if LANG=C "$app" --update > refused.txt; then echo "a wrong checksum went through"; exit 1; fi
cat refused.txt
# It has to be the checksum that stopped it, and not anything else.
grep -q "damaged\|с ошибкой" refused.txt
is --version "$own"
cp right.txt page/SHA256SUMS.txt
is --update "updated to 9.9.9"
is --version 9.9.9
is --update "9.9.9 is the latest version"
ls -l app

# Now with a window and a click on the button. Only where there is a screen that exists in memory.
command -v xvfb-run && command -v xdotool || exit 0
cp first app/fidoo
cat > click.sh <<'END'
HOME=$PWD app/fidoo --lang en --small &
for n in $(seq 1 30); do
  sleep 1
  id=$(xdotool search --name "^Fidoo App$" | head -1) || continue
  [ -n "$id" ] && break
done
sleep 6
import -window root before.png
# The button stands where nothing else can be clicked.
for x in 800 780 760 740; do
  xdotool mousemove --window "$id" $x 31 sleep 0.3 click 1
  sleep 0.5
done
for n in $(seq 1 40); do
  sleep 1
  if pgrep -f "app/fidoo .*--updated" > /dev/null; then
    sleep 4
    import -window root after.png
    pgrep -f "app/fidoo .*--updated" > /dev/null && [ "$(app/fidoo --version)" = 9.9.9 ] && exec pkill -f "app/fidoo .*--updated"
  fi
done
echo "the new version has not started"
exit 1
END
xvfb-run -s "-screen 0 1400x1000x24" timeout 120 sh click.sh
echo "the click has worked"
