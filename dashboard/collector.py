"""Reads CPU and memory of the three MCP servers for dashboard.html.
Run:  pip install psutil   then   python collector.py
"""
import json
import pathlib
import threading
import time
import urllib.request
from collections import deque
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

import psutil

APPS = {"python": 8000, "java": 8080, "rust": 8081}
PORT = 9000
ACTUATOR = "http://127.0.0.1:8090/actuator/metrics/"
RATE, SECONDS = 100, 20          # load test: requests per second, seconds per app
ALLOWED_ORIGINS = {"null", f"http://localhost:{PORT}", f"http://127.0.0.1:{PORT}"}

history = deque(maxlen=300)      # one sample per second = last 5 minutes
results = {}
times = {}                       # latest tool output per app
load = {"running": False, "app": None}
actuator = {}                    # latest JVM metrics from Spring Boot Actuator
lock = threading.Lock()


def find_processes(wanted):
    """Return {app: Process} for whatever is listening on each app's port."""
    found = {}
    for proc in psutil.process_iter():
        try:
            get = getattr(proc, "net_connections", None) or proc.connections
            for c in get(kind="tcp"):
                for app in wanted:
                    if c.status == psutil.CONN_LISTEN and c.laddr.port == APPS[app]:
                        found[app] = proc
        except (psutil.Error, OSError):
            continue
    return found


def sample_forever():
    procs, last_scan = {}, 0.0
    while True:
        started = time.time()
        missing = [a for a in APPS if a not in procs]
        if missing and started - last_scan > 3:
            for app, proc in find_processes(missing).items():
                try:
                    proc.cpu_percent()          # first call only starts the clock
                    procs[app] = proc
                except psutil.Error:
                    pass
            last_scan = started
        time.sleep(1)
        row = {"t": time.time()}
        for app in APPS:
            proc = procs.get(app)
            if proc is None:
                row[app] = None
                continue
            try:
                if not proc.is_running():
                    raise psutil.NoSuchProcess(proc.pid)
                with proc.oneshot():
                    row[app] = {
                        "pid": proc.pid,
                        "cpu": proc.cpu_percent(),              # 100 = one full core
                        "mem": proc.memory_info().rss / 2**20,  # MB
                        "threads": proc.num_threads(),
                        "uptime": time.time() - proc.create_time(),
                    }
            except psutil.Error:
                procs.pop(app, None)
                row[app] = None
        with lock:
            history.append(row)


def metric(name, stat="VALUE", tag=None):
    """Read one Actuator metric. Returns None if it isn't available."""
    url = ACTUATOR + name + (f"?tag={tag}" if tag else "")
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
    try:
        with opener.open(url, timeout=2) as res:
            for m in json.load(res)["measurements"]:
                if m["statistic"] == stat:
                    return m["value"]
    except (OSError, ValueError, KeyError):
        return None


def actuator_forever():
    while True:
        cpu, cores = metric("process.cpu.usage"), metric("system.cpu.count")
        data = {}
        if cpu is not None and cores is not None:
            count = metric("http.server.requests", "COUNT", "uri:/mcp")
            total = metric("http.server.requests", "TOTAL_TIME", "uri:/mcp")
            data = {
                "cpu": cpu * cores * 100,  # same scale as the other charts
                "heap_used": metric("jvm.memory.used", tag="area:heap"),
                "heap_committed": metric("jvm.memory.committed", tag="area:heap"),
                "heap_max": metric("jvm.memory.max", tag="area:heap"),
                "nonheap_used": metric("jvm.memory.used", tag="area:nonheap"),
                "threads": metric("jvm.threads.live"),
                "gc_count": metric("jvm.gc.pause", "COUNT"),
                "gc_seconds": metric("jvm.gc.pause", "TOTAL_TIME"),
                "requests": count,
                "avg_ms": total / count * 1000 if count and total is not None else None,
            }
        with lock:
            actuator.clear()
            actuator.update(data)
        time.sleep(5)


def call_tool(port):
    body = json.dumps({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                       "params": {"name": "get_current_datetime", "arguments": {}}})
    req = urllib.request.Request(
        f"http://127.0.0.1:{port}/mcp", data=body.encode(),
        headers={"Content-Type": "application/json",
                 "Accept": "application/json, text/event-stream"})
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
    with opener.open(req, timeout=5) as res:
        text = res.read().decode()
    if '"result"' not in text or '"isError":true' in text:
        raise RuntimeError(text[:200])
    return json.loads(text)["result"]["content"][0]["text"]


def times_forever():
    """Ask each running server for the time, so the dashboard can show it."""
    while True:
        for app, port in APPS.items():
            with lock:
                up = bool(history and history[-1][app])
            text = None
            if up:
                try:
                    text = call_tool(port)
                except Exception as e:
                    text = f"Tool call failed: {type(e).__name__}"
            with lock:
                times[app] = text
        time.sleep(5)


def load_test():
    try:
        for app, port in APPS.items():
            with lock:
                up = bool(history and history[-1][app])
            if not up:
                continue
            load["app"] = app
            latencies, errors = [], 0
            start = time.time()
            next_at = start
            while time.time() - start < SECONDS:
                t0 = time.perf_counter()
                try:
                    call_tool(port)
                    latencies.append((time.perf_counter() - t0) * 1000)
                except Exception:
                    errors += 1
                next_at += 1 / RATE
                time.sleep(max(0, next_at - time.time()))
            end = time.time()
            time.sleep(1.2)
            with lock:
                rows = [r[app] for r in history if start + 1 <= r["t"] <= end + 1 and r[app]]
            latencies.sort()
            n = len(latencies)
            results[app] = {
                "ok": n, "errors": errors, "rps": n / (end - start),
                "p50": latencies[n // 2] if n else None,
                "p95": latencies[int(n * 0.95)] if n else None,
                "cpu": sum(r["cpu"] for r in rows) / len(rows) if rows else None,
                "mem": max(r["mem"] for r in rows) if rows else None,
            }
            time.sleep(3)
    finally:
        load.update(running=False, app=None)


class Handler(BaseHTTPRequestHandler):
    def reply(self, code, body=b"", ctype="application/json"):
        self.send_response(code)
        origin = self.headers.get("Origin")
        if origin in ALLOWED_ORIGINS:
            self.send_header("Access-Control-Allow-Origin", origin)
        self.send_header("Content-Type", ctype)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def local_request(self):
        host_ok = self.headers.get("Host") in (f"localhost:{PORT}", f"127.0.0.1:{PORT}")
        origin = self.headers.get("Origin")
        return host_ok and (origin is None or origin in ALLOWED_ORIGINS)

    def do_GET(self):
        if not self.local_request():
            return self.reply(403)
        if self.path == "/metrics":
            with lock:
                data = {"history": list(history), "results": results, "load": load,
                        "actuator": actuator, "times": times,
                        "rate": RATE, "seconds": SECONDS, "cores": psutil.cpu_count()}
                body = json.dumps(data).encode()
            return self.reply(200, body)
        page = pathlib.Path(__file__).with_name("dashboard.html")
        if self.path == "/" and page.exists():
            return self.reply(200, page.read_bytes(), "text/html; charset=utf-8")
        self.reply(404)

    def do_POST(self):
        if not self.local_request() or self.path != "/load":
            return self.reply(403)
        with lock:
            if not load["running"]:
                load["running"] = True
                results.clear()
                threading.Thread(target=load_test, daemon=True).start()
        self.reply(202, b"{}")

    def log_message(self, *args):
        pass


if __name__ == "__main__":
    threading.Thread(target=sample_forever, daemon=True).start()
    threading.Thread(target=actuator_forever, daemon=True).start()
    threading.Thread(target=times_forever, daemon=True).start()
    print(f"Collector running. Open dashboard.html or http://localhost:{PORT}")
    ThreadingHTTPServer(("127.0.0.1", PORT), Handler).serve_forever()
