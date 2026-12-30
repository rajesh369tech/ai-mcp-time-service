// MCP time server in TypeScript
import { createServer } from 'node:http';
import { localhostHostValidation, NodeStreamableHTTPServerTransport } from '@modelcontextprotocol/node';
import { McpServer } from '@modelcontextprotocol/server';

const PORT: number = 8003;

const formatter = (timeZone: string): Intl.DateTimeFormat => new Intl.DateTimeFormat('en-US', {
  timeZone, day: '2-digit', month: 'short', year: 'numeric',
  hour: '2-digit', minute: '2-digit', second: '2-digit', hourCycle: 'h23',
});
const chennai = formatter('Asia/Kolkata');
const newYork = formatter('America/New_York');

// dd MMM yyyy, HH:mm:ss
function format(dtf: Intl.DateTimeFormat, date: Date): string {
  const p = Object.fromEntries(dtf.formatToParts(date).map(({ type, value }) => [type, value]));
  return `${p.day} ${p.month} ${p.year}, ${p.hour}:${p.minute}:${p.second}`;
}

function buildServer(): McpServer {
  const server = new McpServer({ name: 'time-server', version: '1.0.0' });
  server.registerTool(
    'get_current_datetime',
    { description: 'Get the current date and time in Chennai, India and New York, USA, formatted as dd MMM yyyy, HH:mm:ss' },
    async () => {
      const now = new Date();
      const text = `Chennai, India: ${format(chennai, now)}\nNew York, USA: ${format(newYork, now)}`;
      return { content: [{ type: 'text', text }] };
    },
  );
  return server;
}

const validateHost = localhostHostValidation();

createServer(async (req, res) => {
  if (!validateHost(req, res)) return;
  if (req.url !== '/mcp' || req.method !== 'POST') {
    res.writeHead(req.url === '/mcp' ? 405 : 404).end();
    return;
  }
  // stateless: a new server and transport for each request
  const server = buildServer();
  const transport = new NodeStreamableHTTPServerTransport({
    sessionIdGenerator: undefined,
    enableJsonResponse: true,
  });
  res.on('close', () => server.close());
  await server.connect(transport);
  await transport.handleRequest(req, res);
}).listen(PORT, '127.0.0.1', () => console.log(`MCP server running at http://localhost:${PORT}/mcp`));
