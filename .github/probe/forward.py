"""Answers as each host a plugin's service reaches, with what the real host answers, and writes both down."""
import http.client, http.server, json, os, ssl, sys, threading, time
GENTLE = "musicbrainz.org"; kept = {}; turn = threading.Lock()
stored = json.load(open("/stored.json"))["answers"] if os.path.isfile("/stored.json") else []
def stood(method, path):
    at, _, query = path.partition("?")
    for one in stored:
        if one["method"] == method and one["path"] == at and ("query" not in one or one["query"] in query.split("&")):
            return (json.dumps(one["body"]) if "body" in one else one.get("text", "")).encode(), one["status"], "application/json", None
seen = open("/seen/asked.jsonl", "a", buffering=1)
class One(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    def log_message(self, *a): pass
    def ask(self):
        host = self.headers.get("Host", "").split(":")[0]
        length = int(self.headers.get("Content-Length") or 0)
        sent = self.rfile.read(length) if length else None
        headers = {k: v for k, v in self.headers.items() if k.lower() not in ("host", "connection", "accept-encoding")}
        print("asked", self.command, host, self.path[:160], flush=True)
        at = (self.server.tls, host, self.command, self.path)
        if host == GENTLE and at not in kept and stood(self.command, self.path): kept[at] = stood(self.command, self.path); print("from the stand-in", flush=True)
        if host == GENTLE: headers["User-Agent"] = "adapter-recording/1.0"; turn.acquire()
        try:
          for again in range(8):
            if at in kept: body, status, kind, to = kept[at]; break
            if host == GENTLE: time.sleep(1.2 + 2 * again)
            made = (http.client.HTTPSConnection if self.server.tls or host == GENTLE else http.client.HTTPConnection)(host, timeout=60)
            made.request(self.command, self.path, sent, {**headers, "Host": host, "Accept-Encoding": "identity"})
            got = made.getresponse(); body = got.read(); status = got.status; kind = got.getheader("Content-Type", ""); to = got.getheader("Location")
            if status != 503: kept[at] = (body, status, kind, to); break
            print("503 said", dict(got.getheaders()), body[:120], flush=True)
        except Exception as why:
            body, status, kind, to = str(why).encode(), 502, "text/plain", None
        finally:
            if host == GENTLE: turn.release()
        seen.write(json.dumps({"tls": self.server.tls, "host": host, "method": self.command, "path": self.path, "status": status, "type": kind, "location": to, "body": body.decode("utf-8", "replace") if "image" not in kind else "<image>"}) + "\n")
        self.send_response(status)
        if kind: self.send_header("Content-Type", kind)
        if to: self.send_header("Location", to)
        self.send_header("Content-Length", str(len(body))); self.end_headers()
        if self.command != "HEAD": self.wfile.write(body)
    do_GET = do_POST = do_PUT = do_HEAD = do_DELETE = ask
def on(port, tls):
    s = http.server.ThreadingHTTPServer(("0.0.0.0", port), One); s.tls = tls
    if tls:
        c = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER); c.load_cert_chain("/keys/server.pem", "/keys/server.key"); s.socket = c.wrap_socket(s.socket, server_side=True)
    threading.Thread(target=s.serve_forever).start()
on(80, False); on(443, True); print("answering", flush=True)
