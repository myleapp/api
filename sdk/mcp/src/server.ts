// Copied by sdk/generator from sdk/generator/templates/mcp/src/server.ts: edit the template.

/**
 * The MCP server of the Myle API: one tool per operation of the document (`./tools.ts`, generated), each calling the
 * TypeScript SDK. Read-only unless `allowWrites`: the tools that write are not even listed. Errors come back as tool
 * errors carrying the API's `code`, its sentence, its `context` and the `requestId`.
 */

import { Server } from '@modelcontextprotocol/sdk/server/index.js';
import { CallToolRequestSchema, ListToolsRequestSchema, type CallToolResult } from '@modelcontextprotocol/sdk/types.js';
import { Myle, MyleApiError, MyleError } from '@myleapp/myle';

import { TOOLS, type ToolDefinition } from './tools.js';
import { VERSION } from './version.js';

export interface ServerOptions {
  /** List and run the tools that create, change or delete (`--allow-writes`). False by default. */
  allowWrites?: boolean;
}

/** The tools a server with these options offers. */
export function toolsFor(options: ServerOptions = {}): ToolDefinition[] {
  return TOOLS.filter((tool) => options.allowWrites === true || !tool.write);
}

function text(value: unknown, isError = false): CallToolResult {
  return { content: [{ type: 'text', text: JSON.stringify(value, null, 2) }], ...(isError ? { isError: true } : {}) };
}

/** Runs one tool: its arguments checked against its required members, then the SDK call, then the answer as JSON. */
export async function runTool(
  myle: Myle,
  tool: ToolDefinition,
  args: Record<string, unknown>,
  signal?: AbortSignal,
): Promise<CallToolResult> {
  const missing = (tool.inputSchema.required ?? []).filter((name) => args[name] === undefined || args[name] === null);
  if (missing.length > 0) return text({ error: `Missing arguments: ${missing.join(', ')}` }, true);
  try {
    return text(await tool.call(myle, args, signal));
  } catch (e) {
    if (e instanceof MyleApiError) {
      return text({ code: e.code, error: e.message, context: e.context, status: e.status, requestId: e.requestId }, true);
    }
    if (e instanceof MyleError) return text({ error: e.message }, true);
    throw e;
  }
}

/** A server over a client of the SDK. Connect it to a transport (`StdioServerTransport` in `index.ts`). */
export function createServer(myle: Myle, options: ServerOptions = {}): Server {
  const tools = toolsFor(options);
  const byName = new Map(tools.map((t) => [t.name, t]));
  const server = new Server(
    { name: 'myle', title: 'Myle API', version: VERSION },
    {
      capabilities: { tools: {} },
      instructions:
        'Tools over the Myle API (farm and business management: articles, companies, API keys…). Ids are opaque ' +
        'strings (article_<uuid>). Organization tools take organizationId (get_me does not tell it: ask the user, or ' +
        'use the organization of the API key). Lists answer one page: pass its nextCursor as cursor for the next. ' +
        'Errors answer {code, error, context}: act on code and context, show error to the user.' +
        (options.allowWrites === true
          ? ' Writes are enabled: confirm with the user before creating, changing or deleting.'
          : ' Read-only: the tools that write are not available.'),
    },
  );
  server.setRequestHandler(ListToolsRequestSchema, () => ({
    tools: tools.map((t) => ({
      name: t.name,
      title: t.title,
      description: t.description,
      inputSchema: t.inputSchema,
      annotations: t.annotations,
    })),
  }));
  server.setRequestHandler(CallToolRequestSchema, async (request, extra) => {
    const tool = byName.get(request.params.name);
    if (!tool) {
      const hidden = TOOLS.some((t) => t.name === request.params.name);
      return text(
        { error: hidden ? `${request.params.name} writes: start the server with --allow-writes` : `Unknown tool ${request.params.name}` },
        true,
      );
    }
    return runTool(myle, tool, (request.params.arguments ?? {}) as Record<string, unknown>, extra.signal);
  });
  return server;
}
