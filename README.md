# Time MCP Server: Python, Java, Rust, Node.js and TypeScript

One MCP tool, `get_current_datetime`, built five times, plus a dashboard that compares CPU, memory and response time.

The tool returns two lines, each in `dd MMM yyyy, HH:mm:ss` format:

```
Chennai, India: 28 Dec 2026, 23:24:00
New York, USA: 28 Dec 2026, 12:54:00
```

---

## 1. Product requirements (PRD)

### 1.1 Problem
An AI model has no clock of its own. We want Claude to fetch the current date and time from a tool that we control, in one fixed format. We also want to learn how MCP servers differ across three languages.

### 1.2 Goals
- Expose the current date and time as an MCP tool.
- Implement the same tool in Python, Java, Rust, JavaScript and TypeScript.
- Connect a server to Claude as a custom connector.
- Compare resource use and latency under the same load.

### 1.3 Non-goals
- Authentication, user accounts or production hosting.
- Storing data.
- Date arithmetic or calendar features.

### 1.4 Users
| User | Need |
|---|---|
| Learner or developer | Understand and run a minimal MCP server |
| Claude user | Ask for the current time and get it in a fixed format |
| Evaluator | Compare the five implementations |

### 1.5 Functional requirements
| ID | Requirement |
|---|---|
| FR1 | Each server lists a tool named `get_current_datetime` |
| FR2 | The tool returns two lines, Chennai and New York, each in `dd MMM yyyy, HH:mm:ss` format, 24-hour clock, English month names |
| FR3 | Timezones are `Asia/Kolkata` and `America/New_York`, with US daylight saving applied automatically |
| FR4 | The tool takes no arguments and behaves the same in all five apps |
| FR5 | Each server serves Streamable HTTP at `/mcp` |
| FR6 | Python and Rust also support stdio for Claude Desktop |
| FR7 | The dashboard shows CPU, memory, threads and uptime for each app |
| FR8 | The dashboard runs a load test and exports samples as CSV |
| FR9 | The dashboard shows JVM metrics from Spring Boot Actuator |
| FR10 | The dashboard shows each app's Chennai and New York times, refreshed every 5 s |

### 1.6 Non-functional requirements
- **Security:** the collector and Actuator listen only on `127.0.0.1`. The tunnel exposes only the MCP server.
- **Portability:** intended for Windows, macOS and Linux. Testing was done on Linux only.
- **Simplicity:** each server is small enough to read in a few minutes.

### 1.7 Acceptance criteria
- `tools/list` returns `get_current_datetime`.
- `tools/call` returns both the Chennai and New York lines in the required format.
- `python test.py` reports 0 failures.
- Claude can call the tool through a custom connector.
- A load test finishes with 0 errors.

### 1.8 Status
| Item | Status |
|---|---|
| Python server | Tested with an MCP client over HTTP |
| Rust server | Tested with an MCP client over HTTP |
| Java server | Not built or tested by the author of this file. You reported the service starting on 8080 (before Actuator was added) |
| Dashboard and Rust collector | Tested with Python and Rust servers, on Linux only |
| Actuator section | Tested only against a fake Actuator |
| VS Code `tasks.json` | Checked as valid JSON, not run in VS Code |
| stdio mode, tunnel, Claude connector | Not tested |

### 1.9 Risks
| Risk | Mitigation |
|---|---|
| Anyone with the tunnel URL can call the server | Stop the tunnel after use |
| Quick tunnel URL changes on restart | Update the connector with the new URL |
| SDK versions change quickly | Versions are pinned |

---

## 2. Architecture

```
Claude ── HTTPS ── Cloudflare tunnel ── MCP server (/mcp)
                                        ├─ Python  :8000
                                        ├─ Java    :8080  (Actuator :8090)
                                        ├─ Rust    :8081
                                        ├─ Node.js :8003

dashboard.html ── collector (Rust) :9000 ── process CPU/memory + Actuator
```

Folder layout:
```
time-mcp/
├── .vscode/     tasks.json
├── python/      server.py, requirements.txt
├── java/        pom.xml, src/
├── rust/        Cargo.toml, Cargo.lock, src/main.rs
├── node/        server.ts, package.json, tsconfig.json
├── test.py
└── collector/   dashboard.html, Cargo.toml, Cargo.lock, src/main.rs
```

---

## 3. Prerequisites

| Tool | Version | Used for |
|---|---|---|
| Python | 3.10 or newer | Python server, `test.py` |
| Java (JDK) and Maven | Java 21 | Java server |
| Rust | Recent stable (built with 1.100.1) | Rust server, collector |
| Node.js and npm | 22.24 used | Node.js and TypeScript servers |
| cloudflared | Current | Public HTTPS address |
| Node.js | Current LTS | MCP Inspector (optional) |

Libraries: `@modelcontextprotocol/server` 2.6.0, `tsx` 4.23.18, `typescript` 7.1.2, `mcp` 2.4.1, Spring Boot 4.1.0 with Spring AI 2.0.2, `rmcp` 3.17.

---

## 4. Run the apps

### Option A: start everything from VS Code

1. Put `tasks.json` in `time-mcp/.vscode/`.
2. Use **File > Open Folder** and pick `time-mcp`.
3. Start the **startTime server** task in one of these ways:
   - **Ctrl+Shift+B** (**Cmd+Shift+B** on Mac)
   - **Terminal > Run Build Task**
   - **Terminal > Run Task > startTime server**
   - Command Palette > `Tasks: Run Task` > `startTime server`
4. Open `http://localhost:9000` when the servers are up.

| Task | Terminal runs | Port |
|---|---|---|
| Python MCP (8000) | virtual environment, install, `server.py` | 8000 |
| Java MCP (8080) | `mvn spring-boot:run` | 8080 |
| Rust MCP (8081) | `cargo run --release` | 8081 |
| Node.js MCP (8003) | `npm install`, `npm start` | 8003 |
| Collector (9000) | `cargo run --release` in `dashboard/collector` | 9000 |

To stop, open the Command Palette and choose **Tasks: Terminate Task > Terminate All Tasks**.

To start on folder open, add `"runOptions": { "runOn": "folderOpen" }` to the `startTime server` task, then allow automatic tasks if VS Code asks.

### Option B: start each app by hand

Use a separate terminal for each, starting from `time-mcp/`.

### Python
```bash
cd python
python -m venv .venv
source .venv/bin/activate        # Windows: .venv\Scripts\activate
pip install -r requirements.txt
python server.py                 # http://localhost:8000/mcp
```

### Java
```bash
cd java
mvn spring-boot:run              # http://localhost:8080/mcp
```

### Rust
```bash
cd rust
cargo run --release              # http://localhost:8081/mcp
```

### Node.js (TypeScript)
```bash
cd typescript
npm install
npm start                        # http://localhost:8003/mcp, runs server.ts through tsx
npm run typecheck                # check types
npm run build                    # compile to dist/
npm run start:compiled           # run the compiled JavaScript on port 8003
```

### Dashboard
```bash
cd dashboard/collector-rs
cargo run --release              # then open http://localhost:9000
```
The collector is written in Rust. Thread counts are shown on Linux only.

---

## 5. Test commands

### Test all apps at once
With the servers running, from `time-mcp/`:
```bash
python test.py
```
It checks the tool list and the output format of each running app, and skips apps that aren't running.

### Test one app

For Java use port 8080, for Python 8000, for Rust 8081.

### List tools
```bash
curl -i http://localhost:8080/mcp \
  -H "Content-Type: application/json" \
  -H "Accept: application/json, text/event-stream" \
  -d '{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}'
```

### Call the tool
```bash
curl -i http://localhost:8080/mcp \
  -H "Content-Type: application/json" \
  -H "Accept: application/json, text/event-stream" \
  -d '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"get_current_datetime","arguments":{}}}'
```

### Windows PowerShell
```powershell
$r = Invoke-RestMethod -Uri http://localhost:8080/mcp -Method Post `
  -ContentType "application/json" `
  -Headers @{ Accept = "application/json, text/event-stream" } `
  -Body '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"get_current_datetime","arguments":{}}}'
$r.result.content
```

### MCP Inspector
```bash
npx @modelcontextprotocol/inspector
```
Choose **Streamable HTTP** and enter the server's `/mcp` address.

### Actuator (Java)
```bash
curl http://localhost:8090/actuator/health
curl http://localhost:8090/actuator/metrics
curl http://localhost:8090/actuator/metrics/process.cpu.usage
curl "http://localhost:8090/actuator/metrics/jvm.memory.used?tag=area:heap"
```

---

## 6. Connect to Claude

Run one tunnel command for the server you want:
```bash
cloudflared tunnel --url http://localhost:8000 --http-host-header localhost:8000   # Python
cloudflared tunnel --url http://localhost:8080                                    # Java
cloudflared tunnel --url http://localhost:8081 --http-host-header localhost:8081   # Rust
```

1. Copy the `https://....trycloudflare.com` address and add `/mcp`.
2. In Claude, open **Customize > Connectors > Add > Add custom connector**.
3. Paste the address, save, and enable the connector in a chat.
4. Ask: "Use time-server to get the current time."

The Free plan allows one custom connector.

For Node.js , use port 8003:
```bash
cloudflared tunnel --url http://localhost:8003 --http-host-header localhost:8003
```

### Claude Desktop (stdio, no tunnel)
```json
{
  "mcpServers": {
    "time-server": {
      "command": "/full/path/to/time-mcp/python/.venv/bin/python",
      "args": ["/full/path/to/time-mcp/python/server.py", "stdio"]
    }
  }
}
```
On Windows the Python path ends in `.venv\Scripts\python.exe`. For Rust, set `command` to the built binary in `rust/target/release/` and `args` to `["stdio"]`.

---

## 7. Sample data

Values are examples; yours will differ.

### Tool call request
```json
{"jsonrpc":"2.0","id":2,"method":"tools/call",
 "params":{"name":"get_current_datetime","arguments":{}}}
```

### Response (shortened)
```json
{"jsonrpc":"2.0","id":2,
 "result":{"content":[{"type":"text","text":"Chennai, India: 28 Dec 2026, 23:24:00\nNew York, USA: 28 Dec 2026, 12:54:00"}]}}
```

### CSV export (format example)
```csv
time,app,cpu_percent,memory_mb,threads
2026-12-27T18:53:01.000Z,python,0,71.72,2
2026-12-27T18:53:01.000Z,rust,0,8.57,3
```

---

## 8. Comparison

### 8.1 Measured results
These were measured with the earlier single-timezone tool.

One run of the dashboard load test: 100 calls per second for 20 seconds per app, on a 2-core Linux machine.

| Metric | Python | Java | Rust |
|---|---|---|---|
| Successful requests | 2000 | Not measured | 2000 |
| Errors | 0 | Not measured | 0 |
| Latency p50 (ms) | 6.62 | Not measured | 5.29 |
| Latency p95 (ms) | 7.51 | Not measured | 6.40 |
| Average CPU (100% = one core) | 19.6 | Not measured | 4.0 |
| Peak memory (MB) | 71.7 | Not measured | 8.6 |

In this run Rust used about one fifth of the CPU and one eighth of the memory of Python. Latency was close. This is a light load and does not show maximum throughput.

### 8.3 Collector: Python vs Rust
Same machine, Python and Rust servers running. CPU is for the collector itself.

| Metric | Python collector | Rust collector |
|---|---|---|
| Idle CPU (100% = one core) | 0.80% | 0.13% |
| CPU during load test | 56.3% | 2.8% |
| Memory after load test (MB) | 89.2 | 5.6 |

The collector also generates the load, so it affects measured latency. With the Rust collector, median latency was 2.38 ms for the Python server and 0.71 ms for the Rust server. Compare results only when they come from the same collector. Table 8.1 used the Python one.

### 8.4 JavaScript vs TypeScript on V8
TypeScript is turned into JavaScript before V8 runs it, so types add no speed or cost while the code runs.
Median of 5 runs, 100 calls per second for 10 s after 500 warm-up calls, on a 2-core Linux machine. The load generator was a Python script, not the dashboard.

| Metric | JavaScript (`node`) | TypeScript (`tsx`) | TypeScript (compiled) |
|---|---|---|---|
| Startup until port open (ms) | 125 | 283 | 128 |
| Latency p50 (ms) | 0.88 | 0.86 | 0.82 |
| CPU (100% = one core) | 9.2 | 9.3 | 8.6 |
| Memory (MB) | 131.2 | 151.4 | 131.0 |

With `tsx`, startup took longer and memory was higher because it translates the code at load time. The small latency and CPU gaps are probably run-to-run variation.

### 8.5 All apps with the Rust collector
One dashboard load test, 100 calls per second for 20 s per app, on a 2-core Linux machine. Java was not running.

| Metric | Python | Rust |  TypeScript (tsx) |
|---|---|---|---|---|
| Latency p50 (ms) | 1.41 | 0.39 |  0.91 |
| Latency p95 (ms) | 1.76 | 0.58 |  1.39 |
| Average CPU % | 14.6 | 3.0 |  11.5 |
| Peak memory (MB) | 71.7 | 8.6 | 131.5 |

### Your Java results
| Metric | Run 1 | Run 2 (warmed up) |
|---|---|---|
| Latency p50 (ms) | | |
| Latency p95 (ms) | | |
| Average CPU % | | |
| Peak memory (MB) | | |

### 8.2 Developer experience (general guidance, not measured)
| Aspect | Python | Java Spring Boot | Rust |
|---|---|---|---|
| Code to write | Least | Moderate, with build config | Most |
| Build step | None | Maven | Cargo, slower first build |
| How a tool is declared | `@mcp.tool()` | `@McpTool` | `#[tool]` |
| Operations support | Add your own | Actuator built into the ecosystem | Add your own |
| Good fit | Prototypes and scripts | Existing Spring services | Small footprint |

---

## 9. Troubleshooting

| Problem | Fix |
|---|---|
| Browser shows nothing at `/mcp` | Expected. Use curl or MCP Inspector |
| `421 Invalid Host header` through a tunnel | Add `--http-host-header` (Python, Rust) |
| Java tool list is empty | Check `@Component`, `@McpTool`, the package and `protocol=STATELESS` |
| Dashboard says collector not reachable | Run `cargo run --release` in `dashboard/collector-rs` |
| "Nothing found on port" | Start that server and check its port |
| Actuator values show `–` | Open `http://localhost:8090/actuator/metrics` and check the startup log |
| Port already in use | Stop the other program using it |
| `startTime server` is not listed | Open the `time-mcp` folder itself and check `.vscode/tasks.json` |
| `mvn`, `cargo` or `python` not found in a task | Add it to PATH, then restart VS Code |
