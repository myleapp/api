#!/usr/bin/env bash
#
# The text of the GitHub release vX.Y.Z (Markdown, on stdout): the contract date, how to install every package,
# how to verify the CLI's archives.
#
#   scripts/release-notes.sh 0.3.0 > notes.md
set -euo pipefail

[ $# -eq 1 ] || { echo "usage: $0 VERSION" >&2; exit 2; }
v=$1
cd "$(dirname "$0")/.."
contract=$(python3 -c 'import json; print(json.load(open("openapi.json"))["info"]["version"])')

cat <<EOF2
Every package of this release is version **$v**, generated from the API document whose contract date is
**$contract** (sent as \`Myle-API-Version\`). What changed in the API: [changelog](https://developers.myleapp.fr/en/changelog).

| Package | Install |
|---|---|
| TypeScript / Node | \`npm install @myleapp/myle@$v\` |
| Python | \`pip install myle==$v\` |
| Rust | \`cargo add myle@$v\` |
| MCP server | \`npx -y @myleapp/myle-mcp@$v\` |
| \`myle\` CLI | \`brew install myleapp/tap/myle\` · \`apt install myle\` / \`dnf install myle\` ([packages.myleapp.fr](https://packages.myleapp.fr)) · \`yay -S myle-bin\` · \`scoop install myleapp/myle\` · \`winget install myleapp.myle\` · \`cargo install myle-cli@$v --locked\` · the archives below |

### Verifying the CLI's archives

\`\`\`sh
cosign verify-blob SHA256SUMS --bundle SHA256SUMS.sigstore.json \\
  --certificate-identity "https://github.com/myleapp/api/.github/workflows/release.yml@refs/tags/v$v" \\
  --certificate-oidc-issuer https://token.actions.githubusercontent.com
sha256sum --ignore-missing -c SHA256SUMS
\`\`\`
EOF2
