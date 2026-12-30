# Myle API: OpenAPI document, official SDKs and the `myle` CLI

The public side of the [Myle API](https://developers.myleapp.fr) (`https://api.myleapp.fr`): the released OpenAPI
document, the official SDKs generated from it, the MCP server and the `myle` command-line tool.

**This repository is generated.** Everything here is written by the Myle monorepo's SDK generator from the released
document, then released by this repository's workflow on a `vX.Y.Z` tag. Read [CONTRIBUTING.md](CONTRIBUTING.md)
before opening a pull request.

| What | Where | Install |
|---|---|---|
| OpenAPI 3.1 document | [`openapi.json`](openapi.json) (also served at `https://api.myleapp.fr/openapi.json`) | — |
| `llms.txt`, `llms-full.txt` | [`llms.txt`](llms.txt), [`llms-full.txt`](llms-full.txt) | — |
| TypeScript / Node SDK | [`sdk/typescript`](sdk/typescript) | `npm install @myleapp/myle` |
| Python SDK | [`sdk/python`](sdk/python) | `pip install myle` |
| Rust SDK | [`sdk/rust`](sdk/rust) | `cargo add myle` |
| Go SDK | [`sdk/go`](sdk/go) (mirrored to `github.com/myleapp/myle-go`) | `go get github.com/myleapp/myle-go` |
| Java SDK | [`sdk/java`](sdk/java) | Maven `fr.myleapp:myle` |
| Scala SDK | [`sdk/scala`](sdk/scala) | sbt `"fr.myleapp" %% "myle-scala"` |
| PHP SDK | [`sdk/php`](sdk/php) (mirrored to `github.com/myleapp/myle-php`) | `composer require myleapp/myle` |
| C#/.NET SDK | [`sdk/csharp`](sdk/csharp) | `dotnet add package Myle` |
| MCP server | [`sdk/mcp`](sdk/mcp) | `npx -y @myleapp/myle-mcp` |
| `myle` CLI | [`sdk/cli`](sdk/cli) | below |

## The `myle` CLI

The Myle API from a terminal, the Stripe CLI's way: `myle login` (in the browser), `myle articles list`,
`myle get /me`. Guide: [developers.myleapp.fr/en/guides/cli](https://developers.myleapp.fr/en/guides/cli).

```sh
# macOS and Linux, Homebrew
brew install myleapp/tap/myle

# Debian, Ubuntu
curl -fsSL https://packages.myleapp.fr/myle.gpg | sudo tee /usr/share/keyrings/myle.gpg >/dev/null
echo "deb [signed-by=/usr/share/keyrings/myle.gpg] https://packages.myleapp.fr/deb stable main" |
  sudo tee /etc/apt/sources.list.d/myle.list
sudo apt update && sudo apt install myle

# Fedora, RHEL
sudo curl -fsSLo /etc/yum.repos.d/myle.repo https://packages.myleapp.fr/rpm/myle.repo
sudo dnf install myle

# Arch Linux (AUR)
yay -S myle-bin

# Windows
scoop bucket add myleapp https://github.com/myleapp/scoop-bucket
scoop install myle
winget install myleapp.myle

# From source (Rust 1.89 or later)
cargo install myle-cli --locked
```

Or download an archive from the [releases](https://github.com/myleapp/api/releases): Linux x86_64 and aarch64
(static, musl), macOS (one universal binary for Apple silicon and Intel), Windows x86_64. Each archive holds the
binary, the shell completions (`completions/`: bash, zsh, fish, PowerShell, elvish), the license and this README.

### Verifying a download

Every release carries `SHA256SUMS`, signed with [Sigstore](https://www.sigstore.dev/) by this repository's release
workflow (keyless: the signature is bound to the workflow and the tag, there is no key to leak), plus a GitHub build
provenance attestation for each archive.

```sh
VERSION=0.2.0
cosign verify-blob SHA256SUMS --bundle SHA256SUMS.sigstore.json \
  --certificate-identity "https://github.com/myleapp/api/.github/workflows/release.yml@refs/tags/v$VERSION" \
  --certificate-oidc-issuer https://token.actions.githubusercontent.com
sha256sum --ignore-missing -c SHA256SUMS
gh attestation verify "myle-$VERSION-x86_64-unknown-linux-musl.tar.gz" --repo myleapp/api   # or this
```

## Versions

One version for every package of a release: `0.<n>.0`, a new minor each time the released document changes. Each
SDK sends the document's contract date as `Myle-API-Version`, so a program keeps the behavior it was written for until
it upgrades. See [Versioning](https://developers.myleapp.fr/en/guides/versioning) and the
[changelog](https://developers.myleapp.fr/en/changelog).

## Security

Found a vulnerability, or a Myle API key in public code? See [SECURITY.md](SECURITY.md).

## License

[Apache-2.0](LICENSE).
