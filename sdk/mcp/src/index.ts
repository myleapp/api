#!/usr/bin/env node
// Copied by sdk/generator from sdk/generator/templates/mcp/src/index.ts: edit the template.
/**
 * `myle-mcp`: the MCP server of the Myle API over stdio.
 *
 *   MYLE_API_KEY=… myle-mcp                  read-only: only the tools that read are offered
 *   MYLE_API_KEY=… myle-mcp --allow-writes   the tools that create, change and delete too
 *
 * Environment: MYLE_API_KEY (required), MYLE_BASE_URL (another API address), MYLE_API_VERSION (another contract
 * date than the SDK's), MYLE_ACCEPT_LANGUAGE (fr or en, the language of error sentences). Logs go to stderr: stdout
 * carries the protocol.
 */

import { StdioServerTransport } from '@modelcontextprotocol/sdk/server/stdio.js';
import { Myle } from '@myleapp/myle';

import { createServer } from './server.js';
import { VERSION } from './version.js';

const USAGE = `myle-mcp ${VERSION}: the MCP server of the Myle API (stdio)

  myle-mcp [--allow-writes]

  --allow-writes   offer the tools that create, change and delete (read-only without it)
  --help           this help

Environment: MYLE_API_KEY (required), MYLE_BASE_URL, MYLE_API_VERSION, MYLE_ACCEPT_LANGUAGE (fr, en).`;

async function main(argv: string[]): Promise<number> {
  const unknown = argv.filter((a) => a !== '--allow-writes' && a !== '--help' && a !== '-h');
  if (argv.includes('--help') || argv.includes('-h')) {
    process.stderr.write(`${USAGE}\n`);
    return 0;
  }
  if (unknown.length > 0) {
    process.stderr.write(`myle-mcp: unknown argument ${unknown[0]}\n\n${USAGE}\n`);
    return 2;
  }
  if (!process.env['MYLE_API_KEY']) {
    process.stderr.write('myle-mcp: set MYLE_API_KEY to a Myle API key (organization or user key)\n');
    return 2;
  }
  const myle = new Myle({
    apiVersion: process.env['MYLE_API_VERSION'] || undefined,
    acceptLanguage: process.env['MYLE_ACCEPT_LANGUAGE'] || undefined,
    myleClient: `mcp/${VERSION}`,
    onDeprecation: (n) =>
      process.stderr.write(`myle-mcp: ${n.operationId} is served with a deprecated behavior${n.sunset ? ` until ${n.sunset}` : ''}\n`),
  });
  const server = createServer(myle, { allowWrites: argv.includes('--allow-writes') });
  await server.connect(new StdioServerTransport());
  return -1; // keep running: the transport ends the process when the client goes away
}

main(process.argv.slice(2)).then(
  (code) => {
    if (code >= 0) process.exit(code);
  },
  (e: unknown) => {
    process.stderr.write(`myle-mcp: ${e instanceof Error ? e.message : String(e)}\n`);
    process.exit(1);
  },
);
