# Contributing

Thank you for looking. Before you write code, know how this repository is made:

- **Everything here is generated.** The SDKs, the MCP server, the CLI, `openapi.json` and the `llms` files are written
  by Myle's SDK generator from the released OpenAPI document, in Myle's private monorepo, and copied here at each
  release. A change made in this repository is overwritten by the next release.
- **Pull requests are read, then applied upstream.** If a pull request fixes a real problem, we make the change in the
  generator or the document, credit you in the commit, and the fix arrives here with the next release; the pull
  request itself is closed, not merged. A small, focused pull request with a test is the easiest to carry over.
- **Issues are welcome**: a bug in an SDK or the CLI, a confusing name, a missing example, a gap in the document.
  Say which package and version, what you did, what you expected and what happened; include the `request_id` of a
  failing call (never an API key).
- **Questions about the API itself** (an endpoint, a right, a limit): the guides at
  [developers.myleapp.fr](https://developers.myleapp.fr) first, then an issue.
- **Security**: never in a public issue; see [SECURITY.md](SECURITY.md).

## Running the tests

The same checks as the release workflow (`.github/workflows/checks.yml`):

```sh
scripts/check.sh            # every package: TypeScript, Python, MCP, Rust and the CLI
```

It needs Node ≥ 20 with npm, [uv](https://docs.astral.sh/uv/), and Rust ≥ 1.89 with clippy. Each package's README
says how to run its own tests alone.

By contributing you agree that your contribution is licensed under the [Apache License 2.0](LICENSE).
