"""Checks every running server.  Run:  python test.py"""
import json
import re
import sys
import urllib.error
import urllib.request

APPS = {"Python": 8000, "Java": 8080, "Rust": 8081, "Node.js": 8003}
STAMP = r"\d{2} [A-Z][a-z]{2} \d{4}, \d{2}:\d{2}:\d{2}"
EXPECTED = re.compile(f"Chennai, India: {STAMP}\nNew York, USA: {STAMP}")


def rpc(port, method, params):
    body = json.dumps({"jsonrpc": "2.0", "id": 1, "method": method, "params": params})
    req = urllib.request.Request(
        f"http://127.0.0.1:{port}/mcp", data=body.encode(),
        headers={"Content-Type": "application/json",
                 "Accept": "application/json, text/event-stream"})
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
    with opener.open(req, timeout=5) as res:
        return json.load(res)["result"]


failed = tested = 0
for name, port in APPS.items():
    try:
        tools = [t["name"] for t in rpc(port, "tools/list", {})["tools"]]
        assert "get_current_datetime" in tools, f"tool not listed: {tools}"
        result = rpc(port, "tools/call", {"name": "get_current_datetime", "arguments": {}})
        text = result["content"][0]["text"]
        assert EXPECTED.fullmatch(text), f"unexpected output: {text!r}"
        print(f"PASS  {name}\n{text}\n")
        tested += 1
    except urllib.error.HTTPError as e:
        print(f"FAIL  {name}: HTTP {e.code}\n")
        failed += 1
    except urllib.error.URLError:
        print(f"SKIP  {name}: nothing running on port {port}\n")
    except Exception as e:
        print(f"FAIL  {name}: {e}\n")
        failed += 1

print(f"{tested} passed, {failed} failed")
sys.exit(1 if failed or not tested else 0)
