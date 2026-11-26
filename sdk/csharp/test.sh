#!/usr/bin/env bash
# The whole check of the .NET SDK, in Docker (nothing to install): locked restore, build (warnings are errors,
# trimming/AOT analyzers on), the xUnit tests, and a trial pack. Runs from any directory; exits non-zero on failure.
# NuGet packages, the CLI's home and build outputs stay inside sdk/csharp (.tools/, bin/, obj/: gitignored).
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# .NET SDK 8.0.427 (runtime 8.0.33, released 2026-10-25), pinned by digest; global.json pins the same SDK.
image="mcr.microsoft.com/dotnet/sdk:8.0.427@sha256:341aa6e8bbaceb1194732328ca27c15bfa9c531687db83a66af3c0c1833f5534"

mkdir -p "$here/.tools/home" "$here/.tools/nuget" "$here/.tools/tmp"
# .NET's named mutexes (NuGet) fail for a uid the container's /etc/passwd does not know: give it an entry.
printf 'root:x:0:0:root:/root:/bin/bash\nmyle:x:%s:%s:myle:/src/.tools/home:/bin/bash\n' "$(id -u)" "$(id -g)" > "$here/.tools/passwd"
printf 'root:x:0:\nmyle:x:%s:\n' "$(id -g)" > "$here/.tools/group"
docker run --rm \
  --user "$(id -u):$(id -g)" \
  --cpus 2 \
  -v "$here:/src" -w /src \
  -v "$here/.tools/passwd:/etc/passwd:ro" \
  -v "$here/.tools/group:/etc/group:ro" \
  -e HOME=/src/.tools/home \
  -e DOTNET_CLI_HOME=/src/.tools/home \
  -e NUGET_PACKAGES=/src/.tools/nuget \
  -e DOTNET_CLI_TELEMETRY_OPTOUT=1 \
  -e DOTNET_NOLOGO=1 \
  -e TMPDIR=/src/.tools/tmp \
  -e DOTNET_SKIP_FIRST_TIME_EXPERIENCE=1 \
  -e DOTNET_GENERATE_ASPNET_CERTIFICATE=false \
  "$image" \
  bash -euo pipefail -c '
    status=0
    {
      dotnet restore Myle.sln --locked-mode -maxcpucount:2 &&
      dotnet build Myle.sln -c Release --no-restore -maxcpucount:2 -p:UseSharedCompilation=false &&
      dotnet test Myle.sln -c Release --no-build --logger "console;verbosity=normal" &&
      dotnet pack src/Myle/Myle.csproj -c Release --no-build -p:IsPackable=true -o .tools/pack
    } || status=$?
    dotnet build-server shutdown >/dev/null 2>&1 || true
    exit $status
  '
