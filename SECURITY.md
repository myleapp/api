# Security policy

## A Myle API key in public code

If you find a Myle API key (`myleOrganizationKey_…`, `myleAccountKey_…`) in a public repository, a log, a paste or
anywhere it should not be, report it as described on the developer portal's leak-report page:
[developers.myleapp.fr/en/guides/authentication#format](https://developers.myleapp.fr/en/guides/authentication#format)
(the token format, how leaked keys are revoked, and who to write to). Do not use the key.

## A vulnerability in the API, an SDK or the CLI

Write to the contact of [security.txt](https://myleapp.fr/.well-known/security.txt) (`contact@myleapp.fr`), in
French or English, with what you found and how to reproduce it. Please do not open a public issue for it. We answer
within a few working days and say when it is fixed.

## Supported versions

The latest release of each package. A fix ships as a new release of every package; older versions are not patched.

## Verifying what you install

Release archives are listed in `SHA256SUMS`, signed keylessly with Sigstore by this repository's release workflow;
npm, PyPI and crates.io packages are published by that workflow through trusted publishing (no long-lived token), with
provenance where the registry records it. See « Verifying a download » in the [README](README.md).
