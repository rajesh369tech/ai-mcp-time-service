//! Reads CPU and memory of the five MCP servers for dashboard.html.
//! Run:  cargo run --release
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::{
    Router,
    extract::State,
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use netstat2::{AddressFamilyFlags, ProtocolFlags, ProtocolSocketInfo, TcpState, get_sockets_info};
use serde_json::{Map, Value, json};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};
use tokio::time::{Instant, sleep, sleep_until};

const APPS: [(&str, u16); 4] = [
    ("python", 8000),
    ("java", 8080),
    ("rust", 8081),
    ("node", 8003),
];
const PORT: u16 = 9000;
const ACTUATOR: &str = "http://127.0.0.1:8090/actuator/metrics/";
const RATE: u32 = 100; // load test: requests per second
const SECONDS: u64 = 20; // load test: seconds per app

#[derive(Default)]
struct Data {
    history: VecDeque<Value>, // one sample per second = last 5 minutes
    results: Map<String, Value>,
    times: Map<String, Value>,
    actuator: Value,
    running: bool,
    app: Option<&'static str>,
}

#[derive(Clone)]
struct Shared {
    data: Arc<Mutex<Data>>,
    http: reqwest::Client,
    cores: usize,
}

impl Shared {
    fn is_up(&self, app: &str) -> bool {
        let data = self.data.lock().unwrap();
        data.history.back().is_some_and(|row| !row[app].is_null())
    }
}

fn now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs_f64()
}

/// Process id listening on each of the wanted ports.
fn listeners() -> HashMap<u16, u32> {
    let families = AddressFamilyFlags::IPV4 | AddressFamilyFlags::IPV6;
    let mut found = HashMap::new();
    for socket in get_sockets_info(families, ProtocolFlags::TCP).unwrap_or_default() {
        if let ProtocolSocketInfo::Tcp(tcp) = &socket.protocol_socket_info {
            if tcp.state == TcpState::Listen {
                if let Some(pid) = socket.associated_pids.first() {
                    found.insert(tcp.local_port, *pid);
                }
            }
        }
    }
    found
}

async fn sample_forever(shared: Shared) {
    let mut system = System::new();
    let kind = ProcessRefreshKind::nothing()
        .with_cpu()
        .with_memory()
        .with_tasks();
    let mut pids: HashMap<&str, Pid> = HashMap::new();
    let mut last_scan: Option<Instant> = None;
    let mut tick = Instant::now();
    loop {
        if pids.len() < APPS.len() && last_scan.is_none_or(|t| t.elapsed().as_secs() >= 3) {
            let found = listeners();
            for (app, port) in APPS {
                if let Some(pid) = found.get(&port) {
                    pids.entry(app).or_insert(Pid::from_u32(*pid));
                }
            }
            last_scan = Some(Instant::now());
        }
        tick += Duration::from_secs(1);
        sleep_until(tick).await;

        let wanted: Vec<Pid> = pids.values().copied().collect();
        system.refresh_processes_specifics(ProcessesToUpdate::Some(&wanted), true, kind);

        let mut row = Map::new();
        row.insert("t".into(), json!(now()));
        for (app, _) in APPS {
            let sample = pids.get(app).and_then(|pid| system.process(*pid)).map(|p| {
                json!({
                    "pid": p.pid().as_u32(),
                    "cpu": p.cpu_usage(), // 100 = one full core
                    "mem": p.memory() as f64 / 1_048_576.0,
                    "threads": p.tasks().map(|t| t.len() + 1), // plus main thread; Linux only
                    "uptime": p.run_time(),
                })
            });
            if sample.is_none() {
                pids.remove(app);
            }
            row.insert(app.into(), json!(sample));
        }
        let mut data = shared.data.lock().unwrap();
        data.history.push_back(Value::Object(row));
        if data.history.len() > 300 {
            data.history.pop_front();
        }
    }
}

async fn call_tool(http: &reqwest::Client, port: u16) -> Result<String, String> {
    let body = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                      "params": {"name": "get_current_datetime", "arguments": {}}});
    let reply: Value = http
        .post(format!("http://127.0.0.1:{port}/mcp"))
        .header("Accept", "application/json, text/event-stream")
        .json(&body)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())?;
    match reply["result"]["content"][0]["text"].as_str() {
        Some(text) if reply["result"]["isError"] != true => Ok(text.to_string()),
        _ => Err(format!("unexpected reply: {reply}")),
    }
}

/// Ask each running server for the time, so the dashboard can show it.
async fn times_forever(shared: Shared) {
    loop {
        for (app, port) in APPS {
            let text = if shared.is_up(app) {
                Some(
                    call_tool(&shared.http, port)
                        .await
                        .unwrap_or_else(|_| "Tool call failed".into()),
                )
            } else {
                None
            };
            shared
                .data
                .lock()
                .unwrap()
                .times
                .insert(app.into(), json!(text));
        }
        sleep(Duration::from_secs(5)).await;
    }
}

/// Read one Actuator metric. Returns None if it isn't available.
async fn metric(http: &reqwest::Client, path: &str, statistic: &str) -> Option<f64> {
    let reply = http.get(format!("{ACTUATOR}{path}")).send().await.ok()?;
    let body: Value = reply.error_for_status().ok()?.json().await.ok()?;
    let list = body["measurements"].as_array()?;
    list.iter().find(|m| m["statistic"] == statistic)?["value"].as_f64()
}

async fn actuator_forever(shared: Shared) {
    loop {
        let h = &shared.http;
        let cpu = metric(h, "process.cpu.usage", "VALUE").await;
        let cores = metric(h, "system.cpu.count", "VALUE").await;
        let data = match (cpu, cores) {
            (Some(cpu), Some(cores)) => {
                let count = metric(h, "http.server.requests?tag=uri:/mcp", "COUNT").await;
                let total = metric(h, "http.server.requests?tag=uri:/mcp", "TOTAL_TIME").await;
                let average = match (count, total) {
                    (Some(c), Some(t)) if c > 0.0 => Some(t / c * 1000.0),
                    _ => None,
                };
                json!({
                    "cpu": cpu * cores * 100.0, // same scale as the other charts
                    "heap_used": metric(h, "jvm.memory.used?tag=area:heap", "VALUE").await,
                    "heap_committed": metric(h, "jvm.memory.committed?tag=area:heap", "VALUE").await,
                    "heap_max": metric(h, "jvm.memory.max?tag=area:heap", "VALUE").await,
                    "nonheap_used": metric(h, "jvm.memory.used?tag=area:nonheap", "VALUE").await,
                    "threads": metric(h, "jvm.threads.live", "VALUE").await,
                    "gc_count": metric(h, "jvm.gc.pause", "COUNT").await,
                    "gc_seconds": metric(h, "jvm.gc.pause", "TOTAL_TIME").await,
                    "requests": count,
                    "avg_ms": average,
                })
            }
            _ => json!({}),
        };
        shared.data.lock().unwrap().actuator = data;
        sleep(Duration::from_secs(5)).await;
    }
}

async fn load_test(shared: Shared) {
    for (app, port) in APPS {
        if !shared.is_up(app) {
            continue;
        }
        shared.data.lock().unwrap().app = Some(app);
        let (mut latencies, mut errors) = (Vec::new(), 0u32);
        let (start, started_at) = (Instant::now(), now());
        let mut next = start;
        while start.elapsed().as_secs() < SECONDS {
            let sent = Instant::now();
            match call_tool(&shared.http, port).await {
                Ok(_) => latencies.push(sent.elapsed().as_secs_f64() * 1000.0),
                Err(_) => errors += 1,
            }
            next += Duration::from_secs(1) / RATE;
            sleep_until(next).await;
        }
        let elapsed = start.elapsed().as_secs_f64();
        let ended_at = now();
        sleep(Duration::from_millis(1200)).await;

        latencies.sort_by(f64::total_cmp);
        let n = latencies.len();
        {
            let mut data = shared.data.lock().unwrap();
            let rows: Vec<&Value> = data
                .history
                .iter()
                .filter(|r| {
                    let t = r["t"].as_f64().unwrap_or(0.0);
                    t >= started_at + 1.0 && t <= ended_at + 1.0 && !r[app].is_null()
                })
                .map(|r| &r[app])
                .collect();
            let cpu: Vec<f64> = rows.iter().filter_map(|r| r["cpu"].as_f64()).collect();
            let result = json!({
                "ok": n,
                "errors": errors,
                "rps": n as f64 / elapsed,
                "p50": latencies.get(n / 2),
                "p95": latencies.get(n * 95 / 100),
                "cpu": (!cpu.is_empty()).then(|| cpu.iter().sum::<f64>() / cpu.len() as f64),
                "mem": rows.iter().filter_map(|r| r["mem"].as_f64()).reduce(f64::max),
            });
            data.results.insert(app.into(), result);
        }
        sleep(Duration::from_secs(3)).await;
    }
    let mut data = shared.data.lock().unwrap();
    data.running = false;
    data.app = None;
}

/// Only this machine's dashboard may talk to the collector.
fn allowed(headers: &HeaderMap) -> Option<Option<String>> {
    let text = |name| {
        headers
            .get(name)
            .and_then(|v: &axum::http::HeaderValue| v.to_str().ok())
    };
    let local = [format!("localhost:{PORT}"), format!("127.0.0.1:{PORT}")];
    let host = text(header::HOST)?;
    if !local.iter().any(|h| h == host) {
        return None;
    }
    match text(header::ORIGIN) {
        None => Some(None),
        Some(o) if o == "null" || local.iter().any(|h| o == format!("http://{h}")) => {
            Some(Some(o.to_string()))
        }
        Some(_) => None,
    }
}

fn reply(origin: Option<String>, status: StatusCode, kind: &str, body: String) -> Response {
    let mut response = (status, [(header::CONTENT_TYPE, kind.to_string())], body).into_response();
    if let Some(value) = origin.and_then(|o| o.parse().ok()) {
        response
            .headers_mut()
            .insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, value);
    }
    response
}

async fn metrics(State(shared): State<Shared>, headers: HeaderMap) -> Response {
    let Some(origin) = allowed(&headers) else {
        return StatusCode::FORBIDDEN.into_response();
    };
    let data = shared.data.lock().unwrap();
    let body = json!({
        "history": data.history, "results": data.results, "actuator": data.actuator,
        "times": data.times, "load": {"running": data.running, "app": data.app},
        "rate": RATE, "seconds": SECONDS, "cores": shared.cores,
    });
    reply(origin, StatusCode::OK, "application/json", body.to_string())
}

async fn start_load(State(shared): State<Shared>, headers: HeaderMap) -> Response {
    let Some(origin) = allowed(&headers) else {
        return StatusCode::FORBIDDEN.into_response();
    };
    let start = {
        let mut data = shared.data.lock().unwrap();
        let start = !data.running;
        if start {
            data.running = true;
            data.results.clear();
        }
        start
    };
    if start {
        tokio::spawn(load_test(shared));
    }
    reply(
        origin,
        StatusCode::ACCEPTED,
        "application/json",
        "{}".into(),
    )
}

async fn page(headers: HeaderMap) -> Response {
    if allowed(&headers).is_none() {
        return StatusCode::FORBIDDEN.into_response();
    }
    for path in ["dashboard.html", "../dashboard.html"] {
        if let Ok(html) = std::fs::read_to_string(path) {
            return reply(None, StatusCode::OK, "text/html; charset=utf-8", html);
        }
    }
    StatusCode::NOT_FOUND.into_response()
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let shared = Shared {
        data: Arc::default(),
        // a new connection per request, like the Python collector
        http: reqwest::Client::builder()
            .no_proxy()
            .pool_max_idle_per_host(0)
            .timeout(Duration::from_secs(5))
            .build()?,
        cores: std::thread::available_parallelism()?.get(),
    };
    tokio::spawn(sample_forever(shared.clone()));
    tokio::spawn(times_forever(shared.clone()));
    tokio::spawn(actuator_forever(shared.clone()));

    let app = Router::new()
        .route("/", get(page))
        .route("/metrics", get(metrics))
        .route("/load", post(start_load))
        .with_state(shared);
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", PORT)).await?;
    println!("Collector running. Open dashboard.html or http://localhost:{PORT}");
    axum::serve(listener, app).await?;
    Ok(())
}
