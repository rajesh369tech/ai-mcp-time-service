use chrono::Utc;
use chrono_tz::{America::New_York, Asia::Kolkata};
use rmcp::{
    ServerHandler, ServiceExt, tool, tool_handler, tool_router,
    transport::{
        stdio,
        streamable_http_server::{
            StreamableHttpServerConfig, StreamableHttpService,
            session::local::LocalSessionManager,
        },
    },
};

#[derive(Clone)]
struct TimeServer;

#[tool_router]
impl TimeServer {
    #[tool(description = "Get the current date and time in Chennai, India and New York, USA, formatted as dd MMM yyyy, HH:mm:ss")]
    fn get_current_datetime(&self) -> String {
        let format = "%d %b %Y, %H:%M:%S";
        let now = Utc::now();
        format!(
            "Chennai, India: {}\nNew York, USA: {}",
            now.with_timezone(&Kolkata).format(format),
            now.with_timezone(&New_York).format(format)
        )
    }
}

#[tool_handler]
impl ServerHandler for TimeServer {}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Local mode for Claude Desktop
    if std::env::args().any(|a| a == "stdio") {
        TimeServer.serve(stdio()).await?.waiting().await?;
        return Ok(());
    }

    // HTTP mode for claude.ai
    let config = StreamableHttpServerConfig::default()
        .with_legacy_session_mode(false)
        .with_json_response(true);

    let service = StreamableHttpService::new(
        || Ok(TimeServer),
        LocalSessionManager::default().into(),
        config,
    );

    let app = axum::Router::new().nest_service("/mcp", service);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:8081").await?;
    println!("MCP server running at http://localhost:8081/mcp");
    axum::serve(listener, app).await?;
    Ok(())
}
