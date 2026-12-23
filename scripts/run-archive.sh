# Inside a container of scripts/check-linux: unpacks an archive and runs the
# command on a copy of the documents, several at a time.
#
#     sh run-archive.sh ARCHIVE DOCUMENTS OUT
set -eu
dir=$(mktemp -d)
tar -xzf "$1" -C "$dir"
p=$(echo "$dir"/*/pandablack)
"$p" --version > "$3/version"
cp -r "$2" "$dir/docs"
cd "$dir/docs"
# --diff writes nothing; then in place, on 8 threads. 1 (would change) and 2
# (a file rejected) are answers, not failures; 3 and a crash are
status=0
"$p" --no-cache -j 8 --diff ./*.md > "$3/diff" 2> "$3/diff-report" || status=$?
[ "$status" -lt 3 ] || { cat "$3/diff-report" >&2; exit 1; }
echo "$status" > "$3/diff-status"
status=0
"$p" --no-cache -j 8 ./*.md 2> "$3/report" || status=$?
[ "$status" -lt 3 ] || { cat "$3/report" >&2; exit 1; }
echo "$status" > "$3/status"
cp -r "$dir/docs" "$3/formatted"
# (Docker runs this as root: the caller removes what is left here)
chmod -R a+rwX "$3/formatted"
[ -s "$3/diff" ] || { echo "nothing was formatted" >&2; exit 1; }
