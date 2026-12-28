import sys
from datetime import datetime
from zoneinfo import ZoneInfo

from mcp.server import MCPServer

mcp = MCPServer("time-server")


@mcp.tool()
def get_current_datetime() -> str:
    """Get the current date and time in Chennai, India and New York, USA, formatted as dd MMM yyyy, HH:mm:ss."""
    fmt = "%d %b %Y, %H:%M:%S"
    chennai = datetime.now(ZoneInfo("Asia/Kolkata"))
    new_york = chennai.astimezone(ZoneInfo("America/New_York"))
    return (f"Chennai, India: {chennai.strftime(fmt)}\n"
            f"New York, USA: {new_york.strftime(fmt)}")


if __name__ == "__main__":
    if "stdio" in sys.argv:
        mcp.run()  # for Claude Desktop (local)
    else:
        # for claude.ai: http://localhost:8000/mcp
        mcp.run(transport="streamable-http", port=8000, stateless_http=True, json_response=True)
