"""One plugin's pinned service with its adapter, real files filed in it, what the adapter says a removal deletes, and what is gone after it."""
import hashlib, json, os, pathlib, re, secrets, shutil, subprocess, sys, time, tomllib, urllib.request, urllib.error
ID = sys.argv[1]; HERE = pathlib.Path(__file__).parent; ROOT = pathlib.Path.cwd()
AT = pathlib.Path(sys.argv[2]).resolve(); shutil.rmtree(AT, ignore_errors=True); AT.mkdir(parents=True)
M = tomllib.load(open(ROOT / "plugin.toml", "rb")); UP, AD = M["service"][0], M["service"][1]
MED = "music" if ID in ("lidarr", "droppedneedle") else "books"; UNIT = "album" if MED == "music" else "book"
SECRET = {one["id"]: secrets.token_hex(16) for one in M["secret"]}; KEY = secrets.token_hex(16)
for s in [*SECRET.values(), KEY]: print("::add-mask::" + s)
failed = []
def sh(*a, ok=True):
    r = subprocess.run([str(x) for x in a], capture_output=True, text=True)
    if ok and r.returncode: raise SystemExit(f"{' '.join(map(str, a))[:300]}\n{r.stdout[-2000:]}{r.stderr[-3000:]}")
    return r.stdout.strip()
def say(name, value): print(f"== {name}: {json.dumps(value, ensure_ascii=False)[:1800]}", flush=True)
def held(name, yes, why=""):
    print(("ok   " if yes else "FAIL ") + name + (f": {why}" if why != "" and not yes else ""), flush=True)
    if not yes: failed.append(name)
def until(what, tries=90, every=2):
    for _ in range(tries):
        try:
            got = what()
            if got: return got
        except Exception: pass
        time.sleep(every)
    return None
def call(method, url, body=None, headers=None, timeout=120):
    q = urllib.request.Request(url, method=method, data=None if body is None else json.dumps(body).encode(), headers={"Content-Type": "application/json", "Accept": "application/json", **(headers or {})})
    try:
        with urllib.request.urlopen(q, timeout=timeout) as r: raw = r.read(); status = r.status
    except urllib.error.HTTPError as e: raw = e.read(); status = e.code
    try: return status, json.loads(raw)
    except Exception: return status, raw.decode("utf-8", "replace")
def ask(contract, op, body=None):
    got = call("POST", f"http://127.0.0.1:18080/lemonfiber/{contract}/v1/{op}", body or {}, {"Authorization": "Bearer " + KEY})
    say(f"{contract}/{op} {json.dumps(body, ensure_ascii=False)[:160]}", got); return got
def direct(method, path, body=None):
    pre = {"lidarr": "/api/v1", "bindery": "/api/v1"}.get(ID, "")
    return call(method, "http://127.0.0.1:18000" + pre + path, body, {"X-Api-Key": SECRET.get("upstream-key") or SECRET.get("api-key") or ""})
hosts = sorted(UP.get("stand_ins", {})); extra = {"lidarr": [], "bindery": ["www.googleapis.com", "covers.openlibrary.org"], "lazylibrarian": ["covers.openlibrary.org"], "droppedneedle": []}[ID]
hosts += [h for h in extra if h not in hosts]
keys = AT / "keys"; keys.mkdir()
sh("openssl", "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "2", "-subj", "/CN=probe", "-keyout", keys/"ca.key", "-out", keys/"ca.pem", "-addext", "basicConstraints=critical,CA:TRUE", "-addext", "keyUsage=critical,keyCertSign,cRLSign")
sh("openssl", "req", "-newkey", "rsa:2048", "-nodes", "-subj", "/CN=probe", "-keyout", keys/"server.key", "-out", keys/"server.csr")
(keys/"ext").write_text("authorityKeyIdentifier=keyid\nbasicConstraints=CA:FALSE\nkeyUsage=critical,digitalSignature,keyEncipherment\nextendedKeyUsage=serverAuth\nsubjectAltName=" + ",".join("DNS:" + h for h in hosts))
sh("openssl", "x509", "-req", "-in", keys/"server.csr", "-CA", keys/"ca.pem", "-CAkey", keys/"ca.key", "-CAcreateserial", "-days", "2", "-extfile", keys/"ext", "-out", keys/"server.pem")
(keys/"bundle.pem").write_text(pathlib.Path("/etc/ssl/certs/ca-certificates.crt").read_text() + (keys/"ca.pem").read_text())
sh("chmod", "-R", "a+rX", keys)
(AT/"seen").mkdir(); sh("docker", "network", "create", "probe", ok=False)
sh("docker", "run", "-d", "--name", "forward", "--network", "probe", "-v", f"{keys}:/keys:ro", "-v", f"{AT/'seen'}:/seen", "-v", f"{HERE/'forward.py'}:/forward.py:ro", *(["-v", f"{ROOT/'stand-ins/musicbrainz.org.json'}:/stored.json:ro"] if ID == "droppedneedle" else []), "python:3-alpine", "python", "/forward.py")
ip = sh("docker", "inspect", "-f", "{{range .NetworkSettings.Networks}}{{.IPAddress}}{{end}}", "forward")
config, data = AT/"config", AT/"data"; config.mkdir()
seeded = ROOT/"config"/ID
if seeded.is_dir(): shutil.copytree(seeded, config, dirs_exist_ok=True)
for f in config.rglob("*"):
    if f.is_file(): f.write_text(re.sub(r"\{\{secret:([a-z-]+)\}\}", lambda m: SECRET[m[1]], f.read_text()))
for d in ("media/music", "media/books", "media/audiobooks", "downloads", "conformance"): (data/d).mkdir(parents=True)
uid = f"{os.getuid()}:{os.getgid()}"
env = {k: (SECRET[v["secret"]] if isinstance(v, dict) else str(v)) for k, v in UP.get("env", {}).items()}
run = ["docker", "run", "-d", "--name", ID, "--network", "probe", "-p", f"127.0.0.1:18000:{UP['listens']}", "-v", f"{config}:{UP.get('config_path', '/config')}", "-v", f"{data}:/data", "-v", f"{keys/'bundle.pem'}:{UP['trusts']}:ro"]
for h in hosts: run += ["--add-host", f"{h}:{ip}"]
if UP["user_mode"] == "puid-env": env |= {"PUID": str(os.getuid()), "PGID": str(os.getgid())}
else: run += ["--user", uid]
for k, v in env.items(): run += ["-e", f"{k}={v}"]
sh(*run, f"{UP['image']}@{UP['digest']}")
adapt = AT/"adapter"; adapt.mkdir(mode=0o700); (adapt/"lemonfiber.key").write_text(KEY)
(adapt/"upstream.json").write_text(json.dumps({k: SECRET[v["secret"]] for k, v in AD["upstream"].items()}))
for f in adapt.iterdir(): f.chmod(0o600)
more = ["-e", f"MUSICBRAINZ_MIRROR=http://musicbrainz.org:80", "--add-host", f"musicbrainz.org:{ip}"] if ID == "droppedneedle" else []
sh("docker", "run", "-d", "--name", ID + "-adapter", "--network", "probe", "-p", "127.0.0.1:18080:8080", "--user", uid, "-v", f"{adapt}:/config", *more, "adapter:pr")
CUR = MED + ".curate"
ready = until(lambda: ask(CUR, "profiles")[0] == 200 and ask("library.curate", "identity")[0] == 200, tries=60, every=5)
def logs():
    for one in (ID, ID + "-adapter", "forward"): print(f"\n#### {one}\n" + subprocess.run(["docker", "logs", "--tail", "120", one], capture_output=True, text=True, errors="replace").__getattribute__("stdout")[-9000:] + subprocess.run(["docker", "logs", "--tail", "120", one], capture_output=True, text=True, errors="replace").stderr[-9000:])
def standing(): return sorted("/data/" + str(p.relative_to(data)) for p in data.rglob("*") if p.is_file() and "/.recycle" not in str(p) or p.is_symlink())
def beneath(places, files): return sorted(f for f in files if any(f == p or f.startswith(p.rstrip("/") + "/") for p in places))
def wants(ref, root, search):
    with_ = {"unit": UNIT, "reference": ref, "root_folder": root, "quality_profile": 1, "search": search}
    if MED == "music": with_["metadata_profile"] = 1
    return ask(CUR, "request", {"ask": with_})
def named(ref): return {"unit": UNIT, "reference": ref}
def compared(name, ref, stays=()):
    """What the adapter names, against what is gone once the service was asked to remove it."""
    if ID == "lidarr": settled()
    before = standing(); say("on disk before", before)
    status, places = ask(CUR, "files", named(ref)); held(f"{name}: files answered", status == 200, places)
    said = beneath(places, before) if status == 200 else []
    held(f"{name}: names files that stand", bool(said), said)
    status, came = ask(CUR, "remove", named(ref)); held(f"{name}: removed", status in (200, 204), came)
    until(lambda: not set(said) & set(standing()), tries=20, every=1); after = standing()
    held(f"{name}: what is gone is exactly what it named", sorted(set(before) - set(after)) == said, {"gone": sorted(set(before) - set(after)), "named": said})
    held(f"{name}: what had to stay stays", all(any(one in f for f in after) for one in stays), after)
def sound(path, seconds, tags):
    path.parent.mkdir(parents=True, exist_ok=True)
    args = ["ffmpeg", "-loglevel", "error", "-y", "-f", "lavfi", "-i", f"anoisesrc=d={seconds}:c=pink:r=8000:a=0.05", "-ac", "1"]
    for k, v in tags.items(): args += ["-metadata", f"{k}={v}"]
    sh(*args, path)
def epub(path, title, author):
    import zipfile
    path.parent.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(path, "w") as z:
        z.writestr("mimetype", "application/epub+zip")
        z.writestr("META-INF/container.xml", '<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="c.opf" media-type="application/oebps-package+xml"/></rootfiles></container>')
        z.writestr("c.opf", f'<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="i"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>{title}</dc:title><dc:creator>{author}</dc:creator><dc:identifier id="i">x</dc:identifier><dc:language>en</dc:language></metadata><manifest/><spine/></package>')
def steps(root):
    status, found = ask(CUR, "lookup", {"unit": UNIT, "term": "conformance", "after": None})
    held("a lookup finds something", status == 200 and bool(found["found"]), found)
    one = found["found"][0]; ref = one["reference"]
    held("nothing is held: no file", ask(CUR, "files", named(ref)) == (200, []))
    status, came = wants(ref, root, ID == "droppedneedle"); held("it is asked for", status == 200 and came.get("state") == "asked", came)
    held("asked for, and still no file", ask(CUR, "files", named(ref)) == (200, []))
    if ID != "lazylibrarian":
        status, came = ask(CUR, "remove", named(ref)); held("it is forgotten", status in (200, 204), came)
        status, came = ask(CUR, "candidate", named(ref)); held("it may be asked for again", status == 200 and came and came.get("state") == "may-ask", came)
    return one
def unfinished(): return [{k: c.get(k) for k in ("name", "status", "queued", "started")} | {"of": {k: (c.get("body") or {}).get(k) for k in ("artistIds", "artistId", "albumId")}} for c in direct("GET", "/command")[1] if c["status"] in ("queued", "started")]
def settled(): return until(lambda: not [c for c in unfinished() if c["name"].startswith(("Refresh", "Rescan"))], tries=120, every=0.5)
def holds(): return {"albums": [(a["id"], a["artistId"], a["title"], a["monitored"]) for a in direct("GET", "/album")[1]], "artists": [(a["id"], a["artistName"], a["monitored"]) for a in direct("GET", "/artist")[1]]}
def raced(ref, root, waits):
    """Asked for and forgotten straight after, and what Lidarr holds of it 6 seconds later."""
    name = "forgotten once Lidarr was done reading" if waits else "forgotten at once"
    status = wants(ref, root, False)[0]; say("at work when it is forgotten", unfinished())
    if waits: held("Lidarr finished reading", bool(settled()))
    gone = ask(CUR, "remove", named(ref))[0]; time.sleep(6); left = holds()
    print(f"RACE {name}: asked {status}, removed {gone}, left {json.dumps(left)}", flush=True)
    again = wants(ref, root, False); print(f"RACE {name}: asked again {again[0]} {json.dumps(again[1])[:200]}", flush=True)
    settled()
    for a in direct("GET", "/album")[1]: direct("DELETE", f"/album/{a['id']}?deleteFiles=true&addImportListExclusion=false")
    for a in direct("GET", "/artist")[1]: direct("DELETE", f"/artist/{a['id']}?deleteFiles=true&addImportListExclusion=false")
    settled(); return not left["albums"] and not left["artists"] and again[0] == 200
def lidarr():
    root = "/data/media/music"; ask("library.curate", "register_root_folder", {"folder": {"media_type": "music", "path": root}})
    first = ask(CUR, "lookup", {"unit": UNIT, "term": "conformance", "after": None})[1]["found"][0]["reference"]
    at_once = [raced(first, root, False) for _ in range(5)]; waited = [raced(first, root, True) for _ in range(5)]
    print("RACE clean at once", at_once, "clean after waiting", waited, flush=True); held("forgetting at once always holds", all(at_once), at_once); held("forgetting after Lidarr is done reading always holds", all(waited), waited)
    one = steps(root); ref = one["reference"]
    def filed(album):
        settled()
        artist = direct("GET", f"/artist/{album['artistId']}")[1]
        release = [r for r in direct("GET", f"/album/{album['id']}")[1]["releases"] if r["monitored"]][0]
        tracks = until(lambda: direct("GET", f"/track?albumId={album['id']}")[1]) or []
        say("tracks", [t["title"] for t in tracks])
        folder = data / pathlib.Path(artist["path"]).relative_to("/data") / re.sub(r"[/:?]", "", album["title"])
        for t in tracks:
            sound(folder / f"{t['absoluteTrackNumber']:02} - track.mp3", max(1, t["duration"] // 1000), {"title": t["title"], "artist": artist["artistName"], "album_artist": artist["artistName"], "album": album["title"], "track": f"{t['absoluteTrackNumber']}/{len(tracks)}", "disc": t["mediumNumber"], "MusicBrainz Album Id": release["foreignReleaseId"], "MusicBrainz Release Group Id": album["foreignAlbumId"], "MusicBrainz Artist Id": artist["foreignArtistId"]})
        direct("POST", "/command", {"name": "RescanFolders", "folders": [artist["path"]], "filter": "none", "addNewArtists": False, "artistIds": [artist["id"]]})
        files = until(lambda: direct("GET", f"/trackfile?albumId={album['id']}")[1], tries=60) or []
        held(f"Lidarr took the files of {album['title']} in", bool(files), files); return folder, artist
    wants(ref, root, False)
    album = [a for a in direct("GET", "/album")[1] if a["foreignAlbumId"] == ref][0]
    folder, artist = filed(album); (folder / "cover.jpg").write_bytes(b"x"); (folder.parent / "biography.txt").write_text("x")
    compared("an album whose artist goes", ref); held("Lidarr holds the artist no more", all(a["id"] != artist["id"] for a in direct("GET", "/artist")[1]))
    wants(ref, root, False); album = until(lambda: [a for a in direct("GET", "/album")[1] if a["foreignAlbumId"] == ref])[0]
    others = until(lambda: [a for a in direct("GET", f"/album?artistId={album['artistId']}")[1] if a["foreignAlbumId"] != ref], tries=30) or []
    if others:
        direct("PUT", "/album/monitor", {"albumIds": [others[0]["id"]], "monitored": True})
        folder, artist = filed(album); (folder / "cover.jpg").write_bytes(b"x")
        compared("an album whose artist stays", ref, stays=["cover.jpg"])
    else: print("NOT PROVEN with real files: an album whose artist stays; Lidarr lists one album of this artist")
def bindery():
    for t, p in (("books", "/data/media/books"),): ask("library.curate", "register_root_folder", {"folder": {"media_type": t, "path": p}})
    say("roots", direct("GET", "/queue/manual-import/folders"))
    root = ask(CUR, "profiles")[1]["root_folders"][0]; one = steps(root); ref = one["reference"]
    def put(kind, files):
        wants(ref, root, False); book = [b for b in direct("GET", "/book?limit=100")[1]["items"] if b["title"] == one["name"]][0]
        base = data / ("media/books" if kind == "ebook" else "media/audiobooks") / "incoming"; shutil.rmtree(base, ignore_errors=True)
        for f in files:
            if f.endswith(".epub"): epub(base / f, one["name"], one["by"])
            else: sound(base / f, 2, {"album": one["name"], "title": f, "artist": one["by"]})
        path = "/data/" + str((base / files[0]).relative_to(data)) if len(files) == 1 and kind == "ebook" else "/data/" + str(base.relative_to(data))
        say("import", direct("POST", "/queue/manual-import", {"path": path, "bookId": book["id"], "format": kind}))
        got = until(lambda: direct("GET", f"/book/{book['id']}")[1].get("bookFiles"), tries=45) or []
        held(f"Bindery took in {files}", bool(got), direct("GET", f"/book/{book['id']}")[1]); say("tracked", got); return got
    if put("ebook", ["One.epub"]): compared("a book of one ebook", ref)
    if put("audiobook", ["One.m4b"]): compared("an audiobook of one file", ref)
    got = put("audiobook", ["01.mp3", "02.mp3", "03.mp3"])
    if got:
        before = standing(); status, came = ask(CUR, "files", named(ref)); held("an audiobook in tracks is not known", status >= 400 and "standing" in str(came), came)
        ask(CUR, "remove", named(ref)); time.sleep(3); held("Bindery leaves every track of it", standing() == before, {"before": before, "after": standing()})
    got = put("ebook", ["Two.epub"])
    if got:
        file = data / pathlib.Path(got[0]["path"]).relative_to("/data"); shutil.copy(file, file.with_suffix(".mobi"))
        status, came = ask(CUR, "files", named(ref)); held("another file of its name beside it is not known", status >= 400 and "beside" in str(came), came)
        ask(CUR, "remove", named(ref)); time.sleep(2); held("and Bindery does delete that one too", not file.with_suffix(".mobi").exists(), standing())
def lazylibrarian():
    root = ask(CUR, "profiles")[1]["root_folders"][0]; steps(root)
    one = ask(CUR, "lookup", {"unit": UNIT, "term": "conformance", "after": None})[1]["found"][0]; ref = one["reference"]
    def said(cmd): return call("GET", f"http://127.0.0.1:18000/api?apikey={SECRET['api-key']}&cmd={cmd}", timeout=300)
    file = data / pathlib.Path(root).relative_to("/data") / one["by"] / one["name"] / f"{one['name']} - {one['by']}.epub"; epub(file, one["name"], one["by"])
    say("library scan", said("forceLibraryScan&wait"))
    stands = until(lambda: (lambda got: got if got[1] and got[1].get("state") in ("here", "partly-here") else None)(ask(CUR, "candidate", named(ref))), tries=30)
    held("LazyLibrarian took the file in", bool(stands), said("getAllBooks")[1])
    before = standing(); say("on disk before", before)
    status, places = ask(CUR, "files", named(ref)); held("a book with a real file: names none, since none goes", (status, places) == (200, []), places)
    status, came = ask(CUR, "remove", named(ref)); held("a book with a real file: the removal is refused", status >= 400 and "deletes no book" in str(came), came)
    time.sleep(10); held("a book with a real file: every file still stands", standing() == before and file.exists(), standing())
def droppedneedle():
    root = "/data/media/music"; ask("library.curate", "register_root_folder", {"folder": {"media_type": "music", "path": root}}); steps(root)
    key = json.loads((adapt/"droppedneedle-key.json").read_text())["key"]; print("::add-mask::" + key)
    def theirs(method, path, body=None): return call(method, "http://127.0.0.1:18000/api/v3" + path, body, {"X-Api-Key": key})
    def mb(path): time.sleep(2); return until(lambda: (lambda got: got[1] if got[0] == 200 else None)(call("GET", "https://musicbrainz.org/ws/2/" + path, None, {"User-Agent": "adapter-recording/1.0"})), tries=8, every=6)
    group = [g for g in ask(CUR, "lookup", {"unit": UNIT, "term": "conformance", "after": None})[1]["found"]][0]["reference"]
    came = mb(f"release?release-group={group}&inc=recordings+artist-credits&limit=1&fmt=json"); held("MusicBrainz names a release of it", bool(came and came["releases"]))
    release = came["releases"][0]; by = release["artist-credit"][0]["artist"]; media = [(m["position"], t) for m in release["media"] for t in m["tracks"]][:6]
    folder = data/"media/music"/re.sub(r"[/:?]", "", by["name"])/re.sub(r"[/:?]", "", release["title"])
    for disc, t in media:
        sound(folder/f"{disc}-{t['position']:02} track.mp3", max(1, (t.get("length") or 1000)//1000), {"title": t["title"], "artist": by["name"], "album_artist": by["name"], "album": release["title"], "track": str(t["position"]), "disc": str(disc), "MusicBrainz Album Id": release["id"], "MusicBrainz Release Group Id": group, "MusicBrainz Album Artist Id": by["id"], "MusicBrainz Artist Id": by["id"], "MusicBrainz Release Track Id": t["id"]})
    (folder/"cover.jpg").write_bytes(b"x")
    say("scan", until(lambda: (lambda got: got if got[0] == 202 else None)(theirs("POST", "/library/scan/runs", {"kind": "incremental", "expected_policy_revision": theirs("GET", "/settings/library")[1]["policy_revision"]})), tries=10, every=3))
    stands = until(lambda: (lambda got: got if got[1].get("track_count") else None)(theirs("GET", f"/library/albums/{group}/status")), tries=90, every=2)
    say("the library", stands); held("DroppedNeedle took the files in", bool(stands) and stands[1]["track_count"] == len(media), theirs("GET", "/library/albums")[1])
    def exact(): return {str(q.relative_to(data)): (q.stat().st_size, q.stat().st_mtime_ns, q.stat().st_ino, hashlib.sha256(q.read_bytes()).hexdigest() if q.is_file() else "") for q in sorted((data/"media").rglob("*"))}
    if stands:
        time.sleep(20); first = exact(); time.sleep(10); held("nothing moves by itself while nobody asks", exact() == first)
        first = exact()
        for _ in range(3): ask(CUR, "files", named(group))
        time.sleep(10); held("asking leaves every name, folder, time and byte as it was", exact() == first, {"before": first, "after": exact()})
        plans = "/library/management/previews"; album = theirs("GET", f"/library/albums/{group}/status")[1]["album_id"]
        def left(): return theirs("POST", plans, {"selection": {"kind": "albums", "ids": [album]}, "expected_settings_revision": theirs("GET", "/settings/library-management")[1]["settings_revision"], "expected_policy_revision": theirs("GET", "/settings/library")[1]["policy_revision"], "include_organized": True})[1]["job_id"]
        def at(job): return {k: theirs("GET", f"{plans}/{job}")[1].get(k) for k in ("mode", "phase", "state", "completed_count", "terminal_code")}
        ready = left(); until(lambda: at(ready)["phase"] == "ready", tries=30, every=1); say("a preview nobody discards", at(ready)); held("the preview nobody discards got ready", at(ready)["phase"] == "ready", at(ready))
        time.sleep(90); held("a preview nobody discards does not apply itself", at(ready)["mode"] == "preview" and at(ready)["phase"] == "ready" and exact() == first, [at(ready), exact()])
        early = left(); sh("docker", "restart", ID); until(lambda: theirs("GET", "/me")[0] == 200, tries=60, every=2); time.sleep(90)
        say("after a restart in the middle", [at(ready), at(early)]); held("nor after a restart, one cut off while it is made included", all(at(j)["mode"] == "preview" and at(j)["phase"] in ("planning", "ready") for j in (ready, early)) and exact() == first, [at(ready), at(early), exact()])
        until(lambda: ask(CUR, "profiles")[0] == 200, tries=30)
        before = standing(); status, came = ask(CUR, "files", named(group)); held("a held album is not known, and says what becomes of its files", status >= 400 and "covers, lyrics, playlists and logs beside" in str(came) and "for good after 30 days" in str(came), came)
        ask(CUR, "remove", named(group)); time.sleep(5); held("DroppedNeedle takes the cover with the music", not (folder/"cover.jpg").exists() and not list(folder.glob("*.mp3")) if folder.exists() else True, {"before": before, "after": standing()}); held("both stand in its recycle bin", sorted(q.name for q in (data/"media/music/.recycle").rglob("*") if q.is_file()) == ["1-01 track.mp3", "cover.jpg"], [str(q) for q in (data/"media/music").rglob("*")]); say("previews left", [(o.get("mode"), o.get("state")) for o in theirs("GET", "/library/management/operations")[1].get("items", [])])
try:
    held("the adapter answers", bool(ready))
    if ready: {"lidarr": lidarr, "bindery": bindery, "lazylibrarian": lazylibrarian, "droppedneedle": droppedneedle}[ID]()
except Exception as why:
    import traceback; traceback.print_exc(); failed.append(f"the probe itself: {why!r}")
finally:
    logs()
    for f in sorted(config.rglob("*.txt")) + sorted(config.rglob("*.log")):
        if "/log" in str(f):
            print(f"\n#### {f.relative_to(config)}"); print("\n".join(l[:260] for l in f.read_text(errors="replace").splitlines() if re.match(r"\d{4}-", l))[-14000:])
print("\nFAILED: " + "; ".join(failed) if failed else "\nEVERYTHING HELD"); sys.exit(bool(failed))
