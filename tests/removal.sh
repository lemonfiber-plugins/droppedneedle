#!/usr/bin/env bash
# What removing an album through the adapter takes: on the image plugin.toml pins, with an album
# filed in its library and a cover, lyrics and a note of somebody's beside the music. The adapter
# says before that it is not known which files go, naming the kinds that do; then the music, the
# cover and the lyrics are gone from the folder and stand in DroppedNeedle's recycle bin, and the
# note stays. Nothing but the stand-in for MusicBrainz is reached, and it holds every answer.
# Usage: tests/removal.sh <the adapter's image>
set -euo pipefail
cd "$(dirname "$0")/.."

adapter="$1"
image="$(sed -n 's/^image *= *"\(.*\)"/\1/p' plugin.toml | head -1)"
image="$image@$(sed -n 's/^digest *= *"\(.*\)"/\1/p' plugin.toml | head -1)"
caddy=ghcr.io/lemonfiber/caddy@sha256:e641298cacac2ddd107f4929f3d66a502dacc034a950154e651c7679081823a9
network=removal-check
unheld=501
release=tests/musicbrainz-release.json
work="$(mktemp -d)"

cleaned() {
  docker rm -f removal-adapter removal-droppedneedle removal-musicbrainz >/dev/null 2>&1 || true
  docker network rm "$network" >/dev/null 2>&1 || true
}

failed() {
  echo "::error::$1"
  for one in droppedneedle adapter musicbrainz; do
    echo "#### $one"
    docker logs --tail 40 "removal-$one" 2>&1 | cut -c1-400 || true
  done
  exit 1
}

secret() { head -c 16 /dev/urandom | od -An -tx1 | tr -d ' \n'; }

masked() { if [[ -n "${GITHUB_ACTIONS:-}" ]]; then echo "::add-mask::$1"; fi; }

address() { docker inspect -f '{{range .NetworkSettings.Networks}}{{.IPAddress}}{{end}}' "$1"; }

# Ask the adapter operation $1 with the body $2: its answer in $said, its status in $status.
asked() {
  status="$(curl -s -m 60 -o "$work/said" -w '%{http_code}' -H "Authorization: Bearer $key" \
    -H 'Content-Type: application/json' -d "$2" \
    "http://$(address removal-adapter):8080/lemonfiber/$1")" || true
  said="$(cat "$work/said" 2>/dev/null || true)"
}

# Ask DroppedNeedle itself with method $1 at $2, with the body $3 where there is one.
theirs() {
  curl -sf -m 60 -X "$1" -H "X-Api-Key: $(jq -r .key "$work/config/droppedneedle-key.json")" \
    -H 'Content-Type: application/json' ${3:+-d "$3"} \
    "http://$(address removal-droppedneedle):8688/api/v3$2"
}

# One text frame $1 of an ID3 tag holding $2, and its own name $3 before it where it has one.
frame() {
  local named="${3:-}" size
  size=$((1 + ${#2} + (${#named} > 0 ? ${#named} + 1 : 0)))
  printf '%s\0\0\0' "$1"
  printf '%b' "\\x$(printf '%02x' "$size")"
  printf '\0\0\3'
  if [[ -n "$named" ]]; then printf '%s\0' "$named"; fi
  printf '%s' "$2"
}

# The one track of the release the stand-in holds, as an MP3 file of silence as long as it is.
track() {
  local tags size
  tags="$work/tags"
  {
    frame TIT2 "$(jq -r '.body.media[0].tracks[0].title' "$release")"
    frame TPE1 "$artist"
    frame TPE2 "$artist"
    frame TALB "$title"
    frame TRCK 1
    frame TPOS 1
    frame TXXX "$(jq -r .body.id "$release")" 'MusicBrainz Album Id'
    frame TXXX "$group" 'MusicBrainz Release Group Id'
    frame TXXX "$(jq -r '.body["artist-credit"][0].artist.id' "$release")" 'MusicBrainz Album Artist Id'
    frame TXXX "$(jq -r '.body["artist-credit"][0].artist.id' "$release")" 'MusicBrainz Artist Id'
    frame TXXX "$(jq -r '.body.media[0].tracks[0].id' "$release")" 'MusicBrainz Release Track Id'
  } > "$tags"
  size="$(wc -c < "$tags")"
  printf 'ID3\4\0\0\0\0'
  printf '%b' "\\x$(printf '%02x' $((size / 128)))\\x$(printf '%02x' $((size % 128)))"
  cat "$tags"
  { printf '\xff\xe3\x18\xc4'; head -c 68 /dev/zero; } > "$work/silence"
  for _ in $(seq 1 12); do
    cat "$work/silence" "$work/silence" > "$work/longer"
    mv "$work/longer" "$work/silence"
  done
  head -c $((72 * ($(jq '.body.media[0].tracks[0].length' "$release") / 72))) "$work/silence"
}

files() { (cd "$1" 2>/dev/null && find . -type f -exec basename {} \; | sort | paste -sd ' ' -) || true; }

trap cleaned EXIT
cleaned
key="$(secret)"
password="$(secret)"
masked "$key"
masked "$password"
group="$(jq -r '.body["release-group"].id' "$release")"
artist="$(jq -r '.body["artist-credit"][0].artist.name' "$release")"
title="$(jq -r .body.title "$release")"
mkdir -p "$work/config" "$work/service" "$work/data/media/music"
chmod 755 "$work"
chmod 700 "$work/config"
printf '%s' "$key" > "$work/config/lemonfiber.key"
jq -n --arg password "$password" '{admin_password: $password}' > "$work/config/upstream.json"
chmod 600 "$work/config"/*

# Every answer held for MusicBrainz, and a status of its own for whatever else is asked.
jq --slurpfile release "$release" --arg unheld "$unheld" '{
  admin: {disabled: true, config: {persist: false}},
  apps: {http: {servers: {musicbrainz: {
    listen: [":80"],
    automatic_https: {disable: true},
    logs: {},
    routes: ([(.answers + $release)[] | {
      match: [{method: [.method], path: [.path]}
        + (if .query then {expression: "{http.request.uri.query}.contains(\(.query | tojson))"} else {} end)],
      handle: [{handler: "static_response", status_code: .status,
        headers: {"Content-Type": ["application/json"]}, body: (.body | tojson)}],
      terminal: true
    }] + [{handle: [{handler: "static_response", status_code: ($unheld | tonumber)}]}])
  }}}}
}' stand-ins/musicbrainz.org.json > "$work/caddy.json"
chmod 644 "$work/caddy.json"

docker network create --internal "$network" >/dev/null
docker run -d --name removal-musicbrainz --network "$network" --network-alias musicbrainz.org \
  -v "$work/caddy.json:/etc/caddy/caddy.json:ro" --entrypoint caddy "$caddy" \
  run --config /etc/caddy/caddy.json >/dev/null
docker run -d --name removal-droppedneedle --network "$network" --network-alias droppedneedle \
  -e PUID="$(id -u)" -e PGID="$(id -g)" -e CACHE_DIR=/app/config/cache -e PORT=8688 \
  -v "$work/service:/app/config" -v "$work/data:/data" "$image" >/dev/null
docker run -d --name removal-adapter --network "$network" --user "$(id -u):$(id -g)" --read-only \
  --cap-drop ALL --security-opt no-new-privileges -e MUSICBRAINZ_MIRROR=http://musicbrainz.org:80 \
  -v "$work/config:/config" "$adapter" >/dev/null

for _ in $(seq 1 90); do
  asked music.curate/v1/profiles '{}'
  [[ "$status" = 200 ]] && break
  sleep 2
done
[[ "$status" = 200 ]] || failed "the adapter did not answer: $status $said"
masked "$(jq -r .key "$work/config/droppedneedle-key.json")"

asked library.curate/v1/register_root_folder \
  '{"folder": {"media_type": "music", "path": "/data/media/music"}}'
[[ "$status" = 2* ]] || failed "the library folder was not registered: $status $said"
folder="$work/data/media/music/$artist/$title"
mkdir -p "$folder"
track > "$folder/01 track.mp3"
printf 'a cover' > "$folder/cover.jpg"
printf '[00:01.00]words\n' > "$folder/01 track.lrc"
printf 'a note' > "$folder/note.txt"
held='01 track.lrc 01 track.mp3 cover.jpg note.txt'
[[ "$(files "$folder")" = "$held" ]] || failed "the album was not laid out: $(files "$folder")"

named="{\"unit\": \"album\", \"reference\": \"$group\"}"
asked music.curate/v1/files "$named"
[[ "$status $said" = '200 []' ]] || failed "an album not held yet was said to have files: $status $said"
revision="$(theirs GET /settings/library | jq -r .policy_revision)"
theirs POST /library/scan/runs \
  "{\"kind\": \"incremental\", \"expected_policy_revision\": \"$revision\"}" >/dev/null \
  || failed "DroppedNeedle did not scan its library"
for _ in $(seq 1 90); do
  asked music.curate/v1/candidate "$named"
  [[ "$(jq -r '.state? // empty' <<< "$said" 2>/dev/null)" = here ]] && break
  sleep 2
done
[[ "$(jq -r '.state? // empty' <<< "$said" 2>/dev/null)" = here ]] \
  || failed "DroppedNeedle did not take the album in: $status $said"

asked music.curate/v1/files "$named"
[[ "$status" = 5* ]] || failed "the files of an album it holds were said to be known: $status $said"
for part in 'the music and any covers, lyrics, playlists and logs beside it' 'its own recycle bin' \
  'deletes them for good after 30 days'; do
  [[ "$said" = *"$part"* ]] || failed "it did not say \"$part\": $said"
done
echo "before: $(jq -r .detail <<< "$said")"
[[ "$(files "$folder")" = "$held" ]] || failed "asking changed the album: $(files "$folder")"

asked music.curate/v1/remove "$named"
[[ "$status" = 2* ]] || failed "the album was not removed: $status $said"
bin="$work/data/media/music/.recycle"
taken='01 track.lrc 01 track.mp3 cover.jpg'
for _ in $(seq 1 30); do
  [[ "$(files "$folder")" = note.txt && "$(files "$bin")" = "$taken" ]] && break
  sleep 1
done
[[ "$(files "$folder")" = note.txt ]] || failed "beside the music stands: $(files "$folder")"
[[ "$(files "$bin")" = "$taken" ]] || failed "in the recycle bin stands: $(files "$bin")"

if docker logs removal-musicbrainz 2>&1 | grep -F "\"status\":$unheld"; then
  failed "MusicBrainz was asked for something the stand-in holds no answer to"
fi
echo "after: the music, its cover and its lyrics stand in the recycle bin, and the note stays"
