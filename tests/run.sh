# Builds the program and runs every check at the same time (about 20 seconds). Ends with an error if one fails.
# The real program runs on an invisible Windows desktop: nothing appears on the screen and no keys are pressed.
# Needs Git Bash, Rust, Python with Pillow, and ten screenshots of a real dig in ../Screenshots. Those are not public,
# because names and chat are visible in them. Without them: cargo test --lib, and tests/installed.py for the installer.
cd "$(dirname "$0")/.."
export PATH="$PATH:$(cygpath "$USERPROFILE")/.cargo/bin" PY="${PY:-python}"
export SP="${SP:-$(cygpath -m "$TEMP")/rune-planner-tests}" CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$(pwd -W)/target}"
mkdir -p "$SP"; CHECK="$CARGO_TARGET_DIR/release/check.exe"
cargo build --release || { echo "BUILD FAILED - nothing was checked"; exit 1; }
A=(); for n in 84 85 86 87 88 89 90 91 92 93; do A+=("../Screenshots/Screenshot ($n).png"); done
bad=0
same() { diff "$1" "$2" > "$SP/diff.txt" && echo "$3: as accepted" || { bad=1; echo "$3: DIFFERENT"; head -20 "$SP/diff.txt"; }; }
LOW="nice -n 19"   # the program parts have to answer in time
for d in user video; do (cd tests && $LOW "$CHECK" digs dig_$d.txt | sed 's/, [0-9.]* s$//' > "$SP/digs_$d.txt") & done
($LOW "$CHECK" walk 60 > "$SP/walk.txt") &
($LOW "$CHECK" outline "${A[@]}" | grep " on " | sed 's/ hits.*//' > "$SP/outline.txt") &
($LOW "$CHECK" play "${A[@]}" | grep -v "=====" > "$SP/play.txt") &
($LOW "$CHECK" play --own=2212,760,2552,1050 "${A[@]}" | grep -v "=====" > "$SP/play_own.txt") &
($LOW "$CHECK" app "${A[@]}" > "$SP/app.txt") &
(cargo test --release --lib 2>&1 | grep "test result" > "$SP/unit.txt") &
for i in 1 2 3 4 5 6 7 8; do "$PY" -X utf8 "tests/drive$i.py" $i > "$SP/drive$i.txt" 2>&1 & done
wait
cat "$SP/digs_user.txt" "$SP/digs_video.txt" > "$SP/digs.txt"
same tests/accepted/walk.txt "$SP/walk.txt" "one Remnant at a time"; same tests/accepted/outline.txt "$SP/outline.txt" "outline of the map"
same tests/accepted/digs.txt "$SP/digs.txt" "matching"; same tests/accepted/play.txt "$SP/play.txt" "screenshots"; same tests/accepted/play.txt "$SP/play_own.txt" "screenshots behind the strip"
cat "$SP/unit.txt"; grep -q "ok. .* 0 failed" "$SP/unit.txt" || bad=1
echo "buttons: $(tail -1 "$SP/app.txt")"; tail -1 "$SP/app.txt" | grep -q "^everything right" || bad=1
for i in 1 2 3 4 5 6 7 8; do
  echo "program part $i: $(tail -1 "$SP/drive$i.txt")"; grep "^WRONG" "$SP/drive$i.txt"
  tail -1 "$SP/drive$i.txt" | grep -q "^everything right" || bad=1
done
exit $bad
