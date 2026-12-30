# myle (command-line tool)

The Myle API from a terminal, with the [Stripe CLI](https://docs.stripe.com/cli)'s commands and habits: if you
know `stripe`, you know `myle`. Built on the Rust SDK (`../rust`), generated from the API's OpenAPI document by
`sdk/generator` (Apache-2.0). Version `0.5.0`, `Myle-API-Version: 2026-11-21`. Guide:
<https://developers.myleapp.fr/en/guides/cli>.

```sh
myle login                                     # the browser: Myle's consent page, then back to the terminal
myle auth status
myle articles list --status ACTIVE --limit 3   # the project's organization, or --organization organization_…
myle articles retrieve article_…
myle articles create -d name="Œufs" -d number=A0012 -d vatRate=5.5 -d unitPrice[amount]=0.45 -d unitPrice[currency]=EUR
myle articles update article_… --name "Œufs bio"
myle articles delete article_… --confirm
myle get /organizations/organization_…/articles --limit 3
myle post /organizations/organization_…/articles -d @article.json
myle articles list --all --format jsonl | jq -r .name
myle invoices retrieve invoice_… --format facturx -o invoice.pdf
myle my-chat-channel-attachments upload-chat chatChannel_… --file ./attachment.pdf
etag=$(myle articles retrieve article_… -i --format json | jq -r '.headers.etag')
```

## Commands

| Command | What |
|---|---|
| `myle login [--no-browser] [--web]` | Logs in with the browser (on a terminal): Myle's consent page, then back to the terminal; with no browser here (`--no-browser`, SSH, no display), an address to open on any device and the code it shows to paste. Kept in the system keyring, else `credentials.toml` (mode 600) |
| `myle login --with-key` · `--interactive` | Reads an API key on stdin (`--interactive`: at a prompt; never as an argument), checks it with `GET /me`, stores it in `config.toml` for the project. Off a terminal, plain `myle login` still does this, with a warning, until the next major version |
| `myle logout [--all]` | Revokes the project's login in Myle and forgets it, even offline (a key: forgets it; revoke the key itself in Myle) |
| `myle auth status` | The credential in use: its kind, where it comes from, the user, its organizations, when it ends (`--format json` for a script; exit 1 when not logged in) |
| `myle auth token` | An access token of the project's login, valid 5 minutes at least, on stdout (`--format json`: `{accessToken, expiresAt}`); never the refresh token |
| `myle config --list` · `--set <key> <value>` · `--unset <key>` | The project's settings: `api_key`, `organization`, `base_url`, `api_version`, `accept_language`, `credential_store` |
| `myle whoami` | Who the credential is (`GET /me`), which project, key id and suffix, as JSON |
| `myle me` | `GET /me` |
| `myle <resource> <verb>` | A resource command: `myle resources` lists them |
| `myle get` / `post` / `patch` / `delete <path>` | Raw HTTP on any path of the API |
| `myle resources` | The resources and their verbs |
| `myle completion --shell bash\|zsh\|fish\|powershell\|elvish` | A completion script, on stdout |
| `myle version` | The CLI's version and its `Myle-API-Version` |

Flags of the calls: `-d key=value` (nested keys `a[b]=c`, arrays `a[]=x`, typed JSON `key:=true`, a whole JSON
body `-d @file.json` or `-d @-` for stdin; on `GET` / `DELETE` they are query parameters), `-H 'Name: value'`
(it replaces the CLI's own header of that name: `-H 'Myle-Client: my-export/1.0.0'`), `-i` / `--show-headers`
(status and headers before the body, on stderr before an error; with `--format json`, one object `{status,
headers, body}`), `-o` / `--output <file>` (the body into a file, `-` for stdout: a file answer as received),
`--idempotency-key`, `--if-match`, `--version <YYYY-MM-DD>` (`Myle-API-Version`), `-c` / `--confirm` (a
`delete` asks on a terminal, and is refused off one, without it).

Global flags: `--api-key` (one-off; `MYLE_API_KEY` too), `-p` / `--project-name` (a profile of the config file),
`--organization` (default: the project's), `--format json|jsonl|<file format>` (JSON, pretty on a terminal and
compact in a pipe; `jsonl` puts a list's items one per line; a file format, `pdf`, with `-o` on a command that
answers files), `--all` / `--auto-paging` (every page of a list), `--max-retries <n>` (`MYLE_MAX_RETRIES`, 2
by default, 0 for none), `--accept-language fr|en` (`MYLE_ACCEPT_LANGUAGE`, or the project's
`accept_language`), `--color on|off|auto`, `--log-level debug|info|warn|error`, `--config <file>`.

## Logging in

`myle login` on a terminal opens Myle's consent page in the browser (`BROWSER`, else `xdg-open`, `open`, the
Windows URL handler; never through a shell): tick the organizations the CLI may reach, « Autoriser », and the
browser comes back to a listener of the CLI on `127.0.0.1`, on a port the system picks. Over SSH, without a
display, or with `--no-browser`, it prints the address to open on any device; the page then shows a code to
paste in the terminal (it expires in 5 minutes). The login (OAuth client `myle-cli`, scope `api`) acts as you,
with your current rights, in the organizations ticked only, and never for what needs a person in Myle web (API
keys, members, subscription, sign-in methods). Its access token lasts 30 minutes and renews itself as you use
the CLI; 90 days unused end it (`cli.login-expired`: run `myle login` again). It shows as « Myle CLI — <this
machine's name> » in Myle, « Applications connectées », where it can be revoked; `myle logout` revokes it too.

It is kept in the system keyring (Keychain, Credential Manager, the Secret Service: « Myle CLI »,
`<project>@<API host>`), else, with a warning, in `credentials.toml` next to `config.toml` (mode 600 in a
directory of mode 700 on Linux and macOS; on Windows, the access the user's profile folder gives).
`MYLE_CREDENTIAL_STORE=file|keyring` or `myle config --set credential_store file` choose; `keyring` refuses the
file (`cli.keyring-unavailable`). One `myle` renews at a time (a lock per project): run as many in parallel
as you like.

Precedence: `--api-key` > `MYLE_API_KEY` > the project's login or key. Scripts and CI keep API keys:
`echo "$MYLE_KEY" | myle login --with-key`, or `MYLE_API_KEY`. A project has one credential: logging in
replaces its key, `--with-key` replaces its login. `myle auth token` gives a fresh access token to another
program (the MCP server, a one-off `curl -H "Authorization: Bearer $(myle auth token)"`).

Errors of the login (exit code 1): `cli.login-cancelled`, `cli.login-timeout` (10 minutes),
`cli.login-state-mismatch`, `cli.login-unavailable` (a Myle server without browser login: use `--with-key`),
`cli.login-expired`, `cli.refresh-unavailable` (Myle could not renew now: still logged in, try again),
`cli.keyring-unavailable`, `cli.not-logged-in`. A `403 auth.session.refused` on an organization not ticked at
the consent gets a `hint` naming it.

## Errors and logs

Errors: the API's error object (`code`, `context`, `error`, `request_id`, plus `retry_after` in seconds when
the API sent `Retry-After`, `hint` when the CLI knows more) as JSON on stderr; exit code 1 (2 for a usage
error). Tokens and codes are never printed or logged, even with `--log-level debug`: only a key's id and
suffix.

In a script: pass `--format json`. Warnings and messages are then off, so stderr holds the error object alone;
`--log-level warn` (or `info`, `debug`) brings them back as JSON lines (`{"level": "warn", "message": …}`).
Read a header with `-i --format json | jq -r '.headers.etag'`: one call gives the headers and the body, which
a create needs (its `id` and `myle-idempotent-replayed`).

## Resources

| Command | HTTP | Summary |
|---|---|---|
| `myle rights list` | `GET /rights` | List the rights |
| `myle search-articles search` | `GET /articles` | Search the articles across organizations |
| `myle search-companies search` | `GET /companies` | Search the companies across organizations |
| `myle search-invoices search` | `GET /invoices` | Search the invoices across organizations |
| `myle search-quotations search` | `GET /quotations` | Search the quotations across organizations |
| `myle search-orders search` | `GET /orders` | Search the orders across organizations |
| `myle search-delivery-notes search` | `GET /delivery-notes` | Search the delivery notes across organizations |
| `myle me` | `GET /me` | Get the signed-in user |
| `myle my-api-keys list` | `GET /me/api-keys` | List my API keys |
| `myle my-api-keys create` | `POST /me/api-keys` | Create a user key |
| `myle my-api-keys retrieve <apiKeyId>` | `GET /me/api-keys/{apiKeyId}` | Get one of my API keys |
| `myle my-api-keys revoke <apiKeyId>` | `DELETE /me/api-keys/{apiKeyId}` | Revoke one of my API keys |
| `myle my-api-keys update <apiKeyId>` | `PATCH /me/api-keys/{apiKeyId}` | Change one of my API keys |
| `myle my-api-keys rotate <apiKeyId>` | `POST /me/api-keys/{apiKeyId}/rotate` | Rotate one of my API keys |
| `myle my-journal get-unread-summary` | `GET /me/journal/unread-summary` | Count what the caller has not read in the journals |
| `myle my-chat get-me-unread-summary` | `GET /me/chat/unread-summary` | Count what the caller has not read in the discussions |
| `myle my-chat get-me-inbox` | `GET /me/chat/inbox` | Get what is waiting for the caller |
| `myle my-chat-blocked-users get-me` | `GET /me/chat/blocked-users` | List the people the caller blocked |
| `myle my-chat-blocked-users block-chat-user <userId>` | `PUT /me/chat/blocked-users/{userId}` | Block a person |
| `myle my-chat-blocked-users unblock-chat-user <userId>` | `DELETE /me/chat/blocked-users/{userId}` | Unblock a person |
| `myle my-chat-messages get-me` | `GET /me/chat-messages` | Search the messages of all the caller's channels |
| `myle my-chat-channels get-me` | `GET /me/chat-channels` | List the caller's channels |
| `myle my-chat-channels get-me-chat-channel <chatChannelId>` | `GET /me/chat-channels/{chatChannelId}` | Get a channel |
| `myle my-chat-channels update-me <chatChannelId>` | `PATCH /me/chat-channels/{chatChannelId}` | Edit a channel |
| `myle my-chat-channels archive <chatChannelId>` | `POST /me/chat-channels/{chatChannelId}/archive` | Archive a channel |
| `myle my-chat-channels unarchive <chatChannelId>` | `POST /me/chat-channels/{chatChannelId}/unarchive` | Restore an archived channel |
| `myle my-chat-channels join <chatChannelId>` | `POST /me/chat-channels/{chatChannelId}/join` | Join a public channel |
| `myle my-chat-channels leave <chatChannelId>` | `POST /me/chat-channels/{chatChannelId}/leave` | Leave a channel |
| `myle my-chat-channels set-notification-level <chatChannelId>` | `PUT /me/chat-channels/{chatChannelId}/notification-level` | Set the notification level of a channel |
| `myle my-chat-channels mark-read <chatChannelId>` | `POST /me/chat-channels/{chatChannelId}/mark-read` | Mark a channel read |
| `myle my-chat-channels signal-chat-typing <chatChannelId>` | `POST /me/chat-channels/{chatChannelId}/typing` | Say the caller is typing in a channel |
| `myle my-chat-channel-members add <chatChannelId> <userId>` | `PUT /me/chat-channels/{chatChannelId}/members/{userId}` | Add a member to a channel |
| `myle my-chat-channel-members remove <chatChannelId> <userId>` | `DELETE /me/chat-channels/{chatChannelId}/members/{userId}` | Remove a member from a channel |
| `myle my-chat-channel-read-receipts list <chatChannelId>` | `GET /me/chat-channels/{chatChannelId}/read-receipts` | List who has read a channel |
| `myle my-chat-channel-activity list <chatChannelId>` | `GET /me/chat-channels/{chatChannelId}/activity` | Count the messages per day |
| `myle my-chat-channel-messages list-chat <chatChannelId>` | `GET /me/chat-channels/{chatChannelId}/messages` | List a channel's messages |
| `myle my-chat-channel-messages create-chat <chatChannelId>` | `POST /me/chat-channels/{chatChannelId}/messages` | Write a message |
| `myle my-chat-channel-messages get-chat <chatChannelId> <chatMessageId>` | `GET /me/chat-channels/{chatChannelId}/messages/{chatMessageId}` | Get a message |
| `myle my-chat-channel-messages delete-chat <chatChannelId> <chatMessageId>` | `DELETE /me/chat-channels/{chatChannelId}/messages/{chatMessageId}` | Delete a message |
| `myle my-chat-channel-messages update-chat <chatChannelId> <chatMessageId>` | `PATCH /me/chat-channels/{chatChannelId}/messages/{chatMessageId}` | Edit a message |
| `myle my-chat-channel-messages report-chat <chatChannelId> <chatMessageId>` | `POST /me/chat-channels/{chatChannelId}/messages/{chatMessageId}/report` | Report a message |
| `myle my-chat-channel-messages get-chat-link-preview <chatChannelId> <chatMessageId>` | `GET /me/chat-channels/{chatChannelId}/messages/{chatMessageId}/link-preview` | Get the card of a link in a message |
| `myle my-chat-channel-messages get-chat-thread <chatChannelId> <chatMessageId>` | `GET /me/chat-channels/{chatChannelId}/messages/{chatMessageId}/thread` | Get a thread |
| `myle my-chat-channel-messages follow-chat-thread <chatChannelId> <chatMessageId>` | `POST /me/chat-channels/{chatChannelId}/messages/{chatMessageId}/follow-thread` | Follow a thread |
| `myle my-chat-channel-messages unfollow-chat-thread <chatChannelId> <chatMessageId>` | `POST /me/chat-channels/{chatChannelId}/messages/{chatMessageId}/unfollow-thread` | Stop following a thread |
| `myle my-chat-channel-messages mark-chat-thread-read <chatChannelId> <chatMessageId>` | `POST /me/chat-channels/{chatChannelId}/messages/{chatMessageId}/mark-thread-read` | Mark a thread read |
| `myle my-chat-channel-message-reactions add-chat-message <chatChannelId> <chatMessageId> <reactionId>` | `PUT /me/chat-channels/{chatChannelId}/messages/{chatMessageId}/reactions/{reactionId}` | React to a message |
| `myle my-chat-channel-message-reactions remove-chat-message <chatChannelId> <chatMessageId> <reactionId>` | `DELETE /me/chat-channels/{chatChannelId}/messages/{chatMessageId}/reactions/{reactionId}` | Take back a reaction to a message |
| `myle my-chat-channel-attachments upload-chat <chatChannelId>` | `POST /me/chat-channels/{chatChannelId}/attachments` | Upload a file to a channel |
| `myle my-chat-channel-attachments delete-chat <chatChannelId> <chatAttachmentId>` | `DELETE /me/chat-channels/{chatChannelId}/attachments/{chatAttachmentId}` | Cancel an upload |
| `myle my-chat-channel-attachments get-chat-transcript <chatChannelId> <chatAttachmentId>` | `GET /me/chat-channels/{chatChannelId}/attachments/{chatAttachmentId}/transcript` | Read the transcript of a voice note |
| `myle my-chat-channel-attachments request-chat-transcript <chatChannelId> <chatAttachmentId>` | `POST /me/chat-channels/{chatChannelId}/attachments/{chatAttachmentId}/transcript` | Transcribe a voice note |
| `myle my-chat-channel-attachments rotate-chat <chatChannelId> <chatAttachmentId>` | `POST /me/chat-channels/{chatChannelId}/attachments/{chatAttachmentId}/rotate` | Rotate a photo of a message |
| `myle my-presence set-me` | `PUT /me/presence` | Declare a device's presence |
| `myle my-presence get-me-settings` | `GET /me/presence/settings` | Get the caller's presence settings |
| `myle my-presence update-me-settings` | `PATCH /me/presence/settings` | Change the caller's presence settings |
| `myle organizations retrieve` | `GET /organizations/{id}` | Get an organization |
| `myle api-keys list` | `GET /organizations/{id}/api-keys` | List the organization's API keys |
| `myle api-keys create` | `POST /organizations/{id}/api-keys` | Create an organization key |
| `myle api-keys retrieve <apiKeyId>` | `GET /organizations/{id}/api-keys/{apiKeyId}` | Get one of the organization's API keys |
| `myle api-keys revoke <apiKeyId>` | `DELETE /organizations/{id}/api-keys/{apiKeyId}` | Revoke one of the organization's API keys |
| `myle api-keys update <apiKeyId>` | `PATCH /organizations/{id}/api-keys/{apiKeyId}` | Change one of the organization's API keys |
| `myle api-keys rotate <apiKeyId>` | `POST /organizations/{id}/api-keys/{apiKeyId}/rotate` | Rotate one of the organization's API keys |
| `myle articles list` | `GET /organizations/{id}/articles` | List the articles |
| `myle articles create` | `POST /organizations/{id}/articles` | Create an article |
| `myle articles list-tags` | `GET /organizations/{id}/articles/tags` | List the articles' tags |
| `myle articles retrieve <articleId>` | `GET /organizations/{id}/articles/{articleId}` | Get an article |
| `myle articles delete <articleId>` | `DELETE /organizations/{id}/articles/{articleId}` | Delete an article |
| `myle articles update <articleId>` | `PATCH /organizations/{id}/articles/{articleId}` | Change an article |
| `myle articles get-neighbors <articleId>` | `GET /organizations/{id}/articles/{articleId}/neighbors` | Get an article's neighbors in the list |
| `myle article-barcodes create <articleId>` | `POST /organizations/{id}/articles/{articleId}/barcodes` | Add a barcode to an article |
| `myle article-barcodes retrieve <articleId> <barcodeId>` | `GET /organizations/{id}/articles/{articleId}/barcodes/{barcodeId}` | Get a barcode of an article |
| `myle article-barcodes delete <articleId> <barcodeId>` | `DELETE /organizations/{id}/articles/{articleId}/barcodes/{barcodeId}` | Remove a barcode from an article |
| `myle article-barcodes update <articleId> <barcodeId>` | `PATCH /organizations/{id}/articles/{articleId}/barcodes/{barcodeId}` | Change a barcode of an article |
| `myle companies list-tags` | `GET /organizations/{id}/companies/tags` | List the companies' tags |
| `myle companies get-neighbors <companyId>` | `GET /organizations/{id}/companies/{companyId}/neighbors` | Get a company's neighbors in a list |
| `myle companies list` | `GET /organizations/{id}/companies` | List the companies |
| `myle companies create` | `POST /organizations/{id}/companies` | Create a company |
| `myle companies retrieve <companyId>` | `GET /organizations/{id}/companies/{companyId}` | Get a company |
| `myle companies delete <companyId>` | `DELETE /organizations/{id}/companies/{companyId}` | Delete a company |
| `myle companies update <companyId>` | `PATCH /organizations/{id}/companies/{companyId}` | Change a company |
| `myle companies get-einvoicing-routing <companyId>` | `GET /organizations/{id}/companies/{companyId}/einvoicing-routing` | Get a customer's e-invoicing routing |
| `myle companies replace-einvoicing-routing <companyId>` | `PUT /organizations/{id}/companies/{companyId}/einvoicing-routing` | Choose a customer's electronic address |
| `myle companies get-sepa-mandate <companyId>` | `GET /organizations/{id}/companies/{companyId}/sepa-mandate` | Get a customer's SEPA mandate |
| `myle company-email-addresses create <companyId>` | `POST /organizations/{id}/companies/{companyId}/email-addresses` | Add an e-mail address to a company |
| `myle company-email-addresses delete <companyId> <companyEmailAddressId>` | `DELETE /organizations/{id}/companies/{companyId}/email-addresses/{companyEmailAddressId}` | Remove an e-mail address from a company |
| `myle company-email-addresses update <companyId> <companyEmailAddressId>` | `PATCH /organizations/{id}/companies/{companyId}/email-addresses/{companyEmailAddressId}` | Change an e-mail address of a company |
| `myle company-email-addresses resubscribe <companyId> <companyEmailAddressId>` | `POST /organizations/{id}/companies/{companyId}/email-addresses/{companyEmailAddressId}/resubscribe` | Subscribe an e-mail address of a company again |
| `myle company-postal-addresses create <companyId>` | `POST /organizations/{id}/companies/{companyId}/postal-addresses` | Add a postal address to a company |
| `myle company-postal-addresses retrieve <companyId> <postalAddressId>` | `GET /organizations/{id}/companies/{companyId}/postal-addresses/{postalAddressId}` | Get a postal address of a company |
| `myle company-postal-addresses delete <companyId> <postalAddressId>` | `DELETE /organizations/{id}/companies/{companyId}/postal-addresses/{postalAddressId}` | Remove a postal address from a company |
| `myle company-postal-addresses update <companyId> <postalAddressId>` | `PATCH /organizations/{id}/companies/{companyId}/postal-addresses/{postalAddressId}` | Change a postal address of a company |
| `myle company-sepa-mandate create-invitation <companyId>` | `POST /organizations/{id}/companies/{companyId}/sepa-mandate/invitation` | Invite a customer to sign a SEPA mandate |
| `myle company-sepa-mandate revoke <companyId>` | `POST /organizations/{id}/companies/{companyId}/sepa-mandate/revoke` | Revoke a customer's SEPA mandate |
| `myle invoices list` | `GET /organizations/{id}/invoices` | List the invoices |
| `myle invoices create` | `POST /organizations/{id}/invoices` | Create a draft invoice |
| `myle invoices list-tags` | `GET /organizations/{id}/invoices/tags` | List the invoices' tags |
| `myle invoices get-eligibility` | `GET /organizations/{id}/invoices/eligibility` | Count what each batch would act on |
| `myle invoices retrieve <invoiceId>` | `GET /organizations/{id}/invoices/{invoiceId}` | Get an invoice |
| `myle invoices delete <invoiceId>` | `DELETE /organizations/{id}/invoices/{invoiceId}` | Delete a draft invoice |
| `myle invoices update <invoiceId>` | `PATCH /organizations/{id}/invoices/{invoiceId}` | Change a draft invoice |
| `myle invoices get-neighbors <invoiceId>` | `GET /organizations/{id}/invoices/{invoiceId}/neighbors` | Get an invoice's neighbors in the list |
| `myle invoices validate <invoiceId>` | `POST /organizations/{id}/invoices/{invoiceId}/validate` | Validate an invoice |
| `myle invoices batch-validate` | `POST /organizations/{id}/invoices/batch-validate` | Validate several invoices |
| `myle invoices batch-share` | `POST /organizations/{id}/invoices/batch-share` | Mark several invoices as handed to their customers |
| `myle invoices batch-create-payments` | `POST /organizations/{id}/invoices/batch-payments` | Record payments on several invoices |
| `myle invoices batch-create-credit-notes` | `POST /organizations/{id}/invoices/batch-credit-notes` | Cancel several invoices with credit notes |
| `myle invoices batch-duplicate` | `POST /organizations/{id}/invoices/batch-duplicate` | Duplicate several invoices as drafts |
| `myle invoices send <invoiceId>` | `POST /organizations/{id}/invoices/{invoiceId}/send` | Send an invoice by e-mail |
| `myle invoices edit <invoiceId>` | `POST /organizations/{id}/invoices/{invoiceId}/edit` | Change a draft's lines, customer or description |
| `myle invoices get-editability <invoiceId>` | `GET /organizations/{id}/invoices/{invoiceId}/editability` | Tell whether a draft can still be changed |
| `myle invoices share <invoiceId>` | `POST /organizations/{id}/invoices/{invoiceId}/share` | Mark an invoice as handed to its customer |
| `myle invoices mark-lost <invoiceId>` | `POST /organizations/{id}/invoices/{invoiceId}/mark-lost` | Write an invoice off as lost |
| `myle invoices unpay <invoiceId>` | `POST /organizations/{id}/invoices/{invoiceId}/unpay` | Take an invoice back to unpaid |
| `myle invoices reinvoice <invoiceId>` | `POST /organizations/{id}/invoices/{invoiceId}/reinvoice` | Re-bill a credit note as a new draft |
| `myle invoices set-corrected-invoice <invoiceId>` | `POST /organizations/{id}/invoices/{invoiceId}/set-corrected-invoice` | Name the invoice a credit note corrects |
| `myle invoices get-einvoice <invoiceId>` | `GET /organizations/{id}/invoices/{invoiceId}/einvoice` | Get an invoice's e-invoice |
| `myle invoices submit-einvoice <invoiceId>` | `POST /organizations/{id}/invoices/{invoiceId}/submit-einvoice` | Submit an invoice through the e-invoicing network |
| `myle invoices debit <invoiceId>` | `POST /organizations/{id}/invoices/{invoiceId}/debit` | Debit an invoice by SEPA |
| `myle invoices refund <invoiceId>` | `POST /organizations/{id}/invoices/{invoiceId}/refund` | Refund an invoice's Stripe payments |
| `myle invoices get-payment-status <invoiceId>` | `GET /organizations/{id}/invoices/{invoiceId}/payment-status` | Get an invoice's payment status |
| `myle invoice-credit-notes create <invoiceId>` | `POST /organizations/{id}/invoices/{invoiceId}/credit-notes` | Cancel an invoice with a credit note |
| `myle invoice-correctable-invoices list <invoiceId>` | `GET /organizations/{id}/invoices/{invoiceId}/correctable-invoices` | List the invoices a credit note can correct |
| `myle invoice-status-history list <invoiceId>` | `GET /organizations/{id}/invoices/{invoiceId}/status-history` | List an invoice's status history |
| `myle invoice-payments list <invoiceId>` | `GET /organizations/{id}/invoices/{invoiceId}/payments` | List an invoice's payments |
| `myle invoice-payments create <invoiceId>` | `POST /organizations/{id}/invoices/{invoiceId}/payments` | Record a payment on an invoice |
| `myle invoice-payments retrieve <invoiceId> <paymentId>` | `GET /organizations/{id}/invoices/{invoiceId}/payments/{paymentId}` | Get a payment of an invoice |
| `myle invoice-payments delete <invoiceId> <paymentId>` | `DELETE /organizations/{id}/invoices/{invoiceId}/payments/{paymentId}` | Remove a payment of an invoice |
| `myle quotations list` | `GET /organizations/{id}/quotations` | List the quotations |
| `myle quotations create` | `POST /organizations/{id}/quotations` | Create a quotation |
| `myle quotations list-tags` | `GET /organizations/{id}/quotations/tags` | List the quotations' tags |
| `myle quotations get-eligibility` | `GET /organizations/{id}/quotations/eligibility` | Count what each batch would act on |
| `myle quotations retrieve <quotationId>` | `GET /organizations/{id}/quotations/{quotationId}` | Get a quotation |
| `myle quotations delete <quotationId>` | `DELETE /organizations/{id}/quotations/{quotationId}` | Delete a quotation |
| `myle quotations update <quotationId>` | `PATCH /organizations/{id}/quotations/{quotationId}` | Change a quotation |
| `myle quotations get-neighbors <quotationId>` | `GET /organizations/{id}/quotations/{quotationId}/neighbors` | Get a quotation's neighbors in the list |
| `myle quotations edit <quotationId>` | `POST /organizations/{id}/quotations/{quotationId}/edit` | Change a quotation's lines, customer or description |
| `myle quotations get-editability <quotationId>` | `GET /organizations/{id}/quotations/{quotationId}/editability` | Tell whether a quotation can still be changed |
| `myle quotations share <quotationId>` | `POST /organizations/{id}/quotations/{quotationId}/share` | Mark a quotation as handed to its customer |
| `myle quotations approve <quotationId>` | `POST /organizations/{id}/quotations/{quotationId}/approve` | Record that the customer accepted a quotation |
| `myle quotations batch-share` | `POST /organizations/{id}/quotations/batch-share` | Mark several quotations as handed to their customers |
| `myle quotations batch-approve` | `POST /organizations/{id}/quotations/batch-approve` | Record that customers accepted several quotations |
| `myle quotations batch-order` | `POST /organizations/{id}/quotations/batch-order` | Turn several accepted quotations into orders |
| `myle quotations cancel <quotationId>` | `POST /organizations/{id}/quotations/{quotationId}/cancel` | Cancel a quotation (refused or withdrawn) |
| `myle quotations extend <quotationId>` | `POST /organizations/{id}/quotations/{quotationId}/extend` | Extend a quotation's validity |
| `myle quotations order <quotationId>` | `POST /organizations/{id}/quotations/{quotationId}/order` | Turn an accepted quotation into an order |
| `myle quotations invoice <quotationId>` | `POST /organizations/{id}/quotations/{quotationId}/invoice` | Bill an accepted quotation |
| `myle quotations send <quotationId>` | `POST /organizations/{id}/quotations/{quotationId}/send` | Send a quotation by e-mail |
| `myle quotation-status-history list <quotationId>` | `GET /organizations/{id}/quotations/{quotationId}/status-history` | List a quotation's status history |
| `myle orders list` | `GET /organizations/{id}/orders` | List the orders |
| `myle orders create` | `POST /organizations/{id}/orders` | Create an order |
| `myle orders list-tags` | `GET /organizations/{id}/orders/tags` | List the orders' tags |
| `myle orders get-eligibility` | `GET /organizations/{id}/orders/eligibility` | Count what each batch would act on |
| `myle orders retrieve <orderId>` | `GET /organizations/{id}/orders/{orderId}` | Get an order |
| `myle orders delete <orderId>` | `DELETE /organizations/{id}/orders/{orderId}` | Delete an order |
| `myle orders update <orderId>` | `PATCH /organizations/{id}/orders/{orderId}` | Change an order |
| `myle orders get-neighbors <orderId>` | `GET /organizations/{id}/orders/{orderId}/neighbors` | Get an order's neighbors in the list |
| `myle orders edit <orderId>` | `POST /organizations/{id}/orders/{orderId}/edit` | Change an order's lines, customer, delivery address or description |
| `myle orders get-editability <orderId>` | `GET /organizations/{id}/orders/{orderId}/editability` | Tell whether an order can still be changed |
| `myle orders share <orderId>` | `POST /organizations/{id}/orders/{orderId}/share` | Mark an order as handed to its customer |
| `myle orders approve <orderId>` | `POST /organizations/{id}/orders/{orderId}/approve` | Record that the customer confirmed an order |
| `myle orders mark-waiting-for-delivery <orderId>` | `POST /organizations/{id}/orders/{orderId}/mark-waiting-for-delivery` | Mark an order as prepared, waiting for its delivery |
| `myle orders cancel <orderId>` | `POST /organizations/{id}/orders/{orderId}/cancel` | Cancel an order |
| `myle orders batch-share` | `POST /organizations/{id}/orders/batch-share` | Mark several orders as handed to their customers |
| `myle orders batch-approve` | `POST /organizations/{id}/orders/batch-approve` | Record that customers confirmed several orders |
| `myle orders get-stock-availability <orderId>` | `GET /organizations/{id}/orders/{orderId}/stock-availability` | List the stocks an order's goods can leave from |
| `myle orders deliver <orderId>` | `POST /organizations/{id}/orders/{orderId}/deliver` | Deliver an order: make its delivery note |
| `myle orders invoice <orderId>` | `POST /organizations/{id}/orders/{orderId}/invoice` | Bill an order |
| `myle orders send <orderId>` | `POST /organizations/{id}/orders/{orderId}/send` | Send an order by e-mail |
| `myle order-status-history list <orderId>` | `GET /organizations/{id}/orders/{orderId}/status-history` | List an order's status history |
| `myle delivery-notes list` | `GET /organizations/{id}/delivery-notes` | List the delivery notes |
| `myle delivery-notes create` | `POST /organizations/{id}/delivery-notes` | Create a delivery note |
| `myle delivery-notes list-tags` | `GET /organizations/{id}/delivery-notes/tags` | List the delivery notes' tags |
| `myle delivery-notes batch-invoice` | `POST /organizations/{id}/delivery-notes/batch-invoice` | Bill several delivery notes: one invoice per customer |
| `myle delivery-notes retrieve <deliveryNoteId>` | `GET /organizations/{id}/delivery-notes/{deliveryNoteId}` | Get a delivery note |
| `myle delivery-notes delete <deliveryNoteId>` | `DELETE /organizations/{id}/delivery-notes/{deliveryNoteId}` | Delete a delivery note |
| `myle delivery-notes update <deliveryNoteId>` | `PATCH /organizations/{id}/delivery-notes/{deliveryNoteId}` | Change a delivery note |
| `myle delivery-notes get-neighbors <deliveryNoteId>` | `GET /organizations/{id}/delivery-notes/{deliveryNoteId}/neighbors` | Get a delivery note's neighbors in the list |
| `myle delivery-notes edit <deliveryNoteId>` | `POST /organizations/{id}/delivery-notes/{deliveryNoteId}/edit` | Change a delivery note's lines, customer, date or description |
| `myle delivery-notes get-editability <deliveryNoteId>` | `GET /organizations/{id}/delivery-notes/{deliveryNoteId}/editability` | Tell whether a delivery note can still be changed |
| `myle delivery-notes invoice <deliveryNoteId>` | `POST /organizations/{id}/delivery-notes/{deliveryNoteId}/invoice` | Bill a delivery note |
| `myle delivery-notes send <deliveryNoteId>` | `POST /organizations/{id}/delivery-notes/{deliveryNoteId}/send` | Send a delivery note by e-mail |
| `myle delivery-note-status-history list <deliveryNoteId>` | `GET /organizations/{id}/delivery-notes/{deliveryNoteId}/status-history` | List a delivery note's status history |
| `myle delivery-modes list` | `GET /organizations/{id}/delivery-modes` | List the delivery modes |
| `myle delivery-modes retrieve <deliveryModeId>` | `GET /organizations/{id}/delivery-modes/{deliveryModeId}` | Get a delivery mode |
| `myle expenses list-paid-with-options` | `GET /organizations/{id}/expenses/paid-with-options` | List the cards an expense can be paid with |
| `myle expenses list` | `GET /organizations/{id}/expenses` | List the expenses |
| `myle expenses create` | `POST /organizations/{id}/expenses` | Create an expense |
| `myle expenses import` | `POST /organizations/{id}/expenses/import` | Make expenses from a document |
| `myle expenses list-supplier-suggestions` | `GET /organizations/{id}/expenses/supplier-suggestions` | List the supplier suggestions of the expense form |
| `myle expenses retrieve <expenseId>` | `GET /organizations/{id}/expenses/{expenseId}` | Get an expense |
| `myle expenses delete <expenseId>` | `DELETE /organizations/{id}/expenses/{expenseId}` | Delete an expense |
| `myle expenses update <expenseId>` | `PATCH /organizations/{id}/expenses/{expenseId}` | Correct an expense |
| `myle expenses get-neighbors <expenseId>` | `GET /organizations/{id}/expenses/{expenseId}/neighbors` | Get an expense's neighbors in the list |
| `myle expenses submit <expenseId>` | `POST /organizations/{id}/expenses/{expenseId}/submit` | Submit an expense for review |
| `myle expenses approve <expenseId>` | `POST /organizations/{id}/expenses/{expenseId}/approve` | Approve an expense: book it to the ledger |
| `myle expenses refuse <expenseId>` | `POST /organizations/{id}/expenses/{expenseId}/refuse` | Refuse an expense |
| `myle expenses reextract <expenseId>` | `POST /organizations/{id}/expenses/{expenseId}/reextract` | Read an expense's document again |
| `myle expenses get-document <expenseId>` | `GET /organizations/{id}/expenses/{expenseId}/document` | Download an expense's document |
| `myle expenses rotate-document <expenseId>` | `POST /organizations/{id}/expenses/{expenseId}/document/rotate` | Rotate the photo of a receipt |
| `myle expense-claimants list` | `GET /organizations/{id}/expenses/claimants` | List the people who claim expenses |
| `myle expense-claimants retrieve <userId>` | `GET /organizations/{id}/expenses/claimants/{userId}` | Get a claimant |
| `myle expense-claimants update <userId>` | `PATCH /organizations/{id}/expenses/claimants/{userId}` | Set a claimant up |
| `myle expense-claimants get-summary <userId>` | `GET /organizations/{id}/expenses/claimants/{userId}/summary` | Download a person's monthly summary |
| `myle expense-reimbursements preview` | `POST /organizations/{id}/expenses/reimbursements/preview` | Preview a reimbursement |
| `myle expense-reimbursements list` | `GET /organizations/{id}/expenses/reimbursements` | List the reimbursements |
| `myle expense-reimbursements create` | `POST /organizations/{id}/expenses/reimbursements` | Reimburse expenses |
| `myle expense-reimbursements retrieve <expenseReimbursementId>` | `GET /organizations/{id}/expenses/reimbursements/{expenseReimbursementId}` | Get a reimbursement |
| `myle expense-reimbursements cancel <expenseReimbursementId>` | `POST /organizations/{id}/expenses/reimbursements/{expenseReimbursementId}/cancel` | Cancel a reimbursement |
| `myle mileage get-summary` | `GET /organizations/{id}/mileage/summary` | Get a person's year of allowances |
| `myle mileage create-claim` | `POST /organizations/{id}/mileage/claims` | Claim a month's allowance |
| `myle mileage create-regularization` | `POST /organizations/{id}/mileage/regularizations` | Regularize a year's allowances |
| `myle mileage-vehicles list` | `GET /organizations/{id}/mileage/vehicles` | List the vehicles |
| `myle mileage-vehicles create` | `POST /organizations/{id}/mileage/vehicles` | Register a vehicle |
| `myle mileage-vehicles retrieve <mileageVehicleId>` | `GET /organizations/{id}/mileage/vehicles/{mileageVehicleId}` | Get a vehicle |
| `myle mileage-vehicles update <mileageVehicleId>` | `PATCH /organizations/{id}/mileage/vehicles/{mileageVehicleId}` | Change a vehicle |
| `myle mileage-trips list` | `GET /organizations/{id}/mileage/trips` | List the trips |
| `myle mileage-trips create` | `POST /organizations/{id}/mileage/trips` | Record a trip |
| `myle mileage-trips retrieve <mileageTripId>` | `GET /organizations/{id}/mileage/trips/{mileageTripId}` | Get a trip |
| `myle mileage-trips delete <mileageTripId>` | `DELETE /organizations/{id}/mileage/trips/{mileageTripId}` | Delete a trip |
| `myle mileage-trips update <mileageTripId>` | `PATCH /organizations/{id}/mileage/trips/{mileageTripId}` | Correct a trip |
| `myle inbound-mail retrieve` | `GET /organizations/{id}/inbound-mail` | Get the deposit mailbox |
| `myle inbound-mail regenerate-address` | `POST /organizations/{id}/inbound-mail/regenerate` | Make or replace the deposit address |
| `myle inbound-mail list-messages` | `GET /organizations/{id}/inbound-mail/messages` | List the messages received |
| `myle inbound-mail-senders list` | `GET /organizations/{id}/inbound-mail/senders` | List the trusted senders |
| `myle inbound-mail-senders create` | `POST /organizations/{id}/inbound-mail/senders` | Trust a sender |
| `myle inbound-mail-senders delete <inboundMailSenderId>` | `DELETE /organizations/{id}/inbound-mail/senders/{inboundMailSenderId}` | Forget a sender |
| `myle journal-notes list` | `GET /organizations/{id}/journal-notes` | List the journal's notes |
| `myle journal-notes create` | `POST /organizations/{id}/journal-notes` | File a note in the journal |
| `myle journal-notes list-pinned` | `GET /organizations/{id}/journal-notes/pinned` | List the pinned notes |
| `myle journal-notes list-tags` | `GET /organizations/{id}/journal-notes/tags` | List the journal's tags |
| `myle journal-notes list-activity` | `GET /organizations/{id}/journal-notes/activity` | Count the notes per day |
| `myle journal-notes list-journal-read-receipts` | `GET /organizations/{id}/journal-notes/read-receipts` | List who has read the journal |
| `myle journal-notes mark-journal-read` | `POST /organizations/{id}/journal-notes/mark-read` | Mark the journal read |
| `myle journal-notes retrieve <journalNoteId>` | `GET /organizations/{id}/journal-notes/{journalNoteId}` | Get a journal note |
| `myle journal-notes delete <journalNoteId>` | `DELETE /organizations/{id}/journal-notes/{journalNoteId}` | Delete a journal note |
| `myle journal-notes update <journalNoteId>` | `PATCH /organizations/{id}/journal-notes/{journalNoteId}` | Edit a journal note |
| `myle journal-notes pin <journalNoteId>` | `POST /organizations/{id}/journal-notes/{journalNoteId}/pin` | Pin a journal note |
| `myle journal-notes unpin <journalNoteId>` | `POST /organizations/{id}/journal-notes/{journalNoteId}/unpin` | Unpin a journal note |
| `myle journal-note-revisions list <journalNoteId>` | `GET /organizations/{id}/journal-notes/{journalNoteId}/revisions` | List a journal note's prior versions |
| `myle journal-note-reactions add <journalNoteId> <reactionId>` | `PUT /organizations/{id}/journal-notes/{journalNoteId}/reactions/{reactionId}` | React to a journal note |
| `myle journal-note-reactions remove <journalNoteId> <reactionId>` | `DELETE /organizations/{id}/journal-notes/{journalNoteId}/reactions/{reactionId}` | Take back a reaction to a journal note |
| `myle einvoicing-resource retrieve` | `GET /organizations/{id}/einvoicing` | Get the organization's e-invoicing |
| `myle einvoicing-resource connect` | `POST /organizations/{id}/einvoicing/connect` | Start connecting the organization to SuperPDP |
| `myle einvoicing-resource disconnect` | `POST /organizations/{id}/einvoicing/disconnect` | Disconnect the organization from SuperPDP |
| `myle einvoicing-resource sync` | `POST /organizations/{id}/einvoicing/sync` | Read the verification statuses from SuperPDP |
| `myle einvoicing-resource get-address` | `GET /organizations/{id}/einvoicing/address` | Get the organization's electronic address |
| `myle einvoicing-resource replace-address` | `PUT /organizations/{id}/einvoicing/address` | Choose the organization's electronic address |
| `myle einvoices list-outgoing-failures` | `GET /organizations/{id}/einvoices/outgoing-failures` | List the failed submissions |
| `myle incoming-einvoices list` | `GET /organizations/{id}/incoming-einvoices` | List the incoming e-invoices |
| `myle incoming-einvoices retrieve <incomingEinvoiceId>` | `GET /organizations/{id}/incoming-einvoices/{incomingEinvoiceId}` | Get an incoming e-invoice |
| `myle incoming-einvoices accept <incomingEinvoiceId>` | `POST /organizations/{id}/incoming-einvoices/{incomingEinvoiceId}/accept` | Accept an incoming e-invoice |
| `myle incoming-einvoices refuse <incomingEinvoiceId>` | `POST /organizations/{id}/incoming-einvoices/{incomingEinvoiceId}/refuse` | Refuse an incoming e-invoice |
| `myle incoming-einvoices dispute <incomingEinvoiceId>` | `POST /organizations/{id}/incoming-einvoices/{incomingEinvoiceId}/dispute` | Dispute an incoming e-invoice |
| `myle incoming-einvoices accept-partially <incomingEinvoiceId>` | `POST /organizations/{id}/incoming-einvoices/{incomingEinvoiceId}/accept-partially` | Accept an incoming e-invoice in part |
| `myle incoming-einvoices mark-paid <incomingEinvoiceId>` | `POST /organizations/{id}/incoming-einvoices/{incomingEinvoiceId}/mark-paid` | Mark an incoming e-invoice paid |
| `myle payments-account-resource retrieve` | `GET /organizations/{id}/payments-account` | Get the organization's Stripe account |
| `myle payments-account-resource start-onboarding` | `POST /organizations/{id}/payments-account/onboarding` | Start or resume the Stripe onboarding |
| `myle payments-account-resource create-dashboard-link` | `POST /organizations/{id}/payments-account/dashboard-link` | Open the Stripe dashboard |
| `myle payments-account-resource get-online-payment-setting` | `GET /organizations/{id}/payments-account/online-payment` | Get the online payment of invoices |
| `myle payments-account-resource replace-online-payment-setting` | `PUT /organizations/{id}/payments-account/online-payment` | Turn the online payment of invoices on or off |
| `myle payments-account-resource list-sepa-fees` | `GET /organizations/{id}/payments-account/sepa-fees` | List the SEPA debits' fees |
| `myle payments-account-resource get-sepa-quota` | `GET /organizations/{id}/payments-account/sepa-quota` | Get the SEPA quota |
| `myle chart-accounts list` | `GET /organizations/{id}/chart-accounts` | List the chart of accounts |
| `myle chart-account-mappings list` | `GET /organizations/{id}/chart-account-mappings` | List the account mappings |
| `myle journal-entries list` | `GET /organizations/{id}/journal-entries` | List the journal entries |
| `myle journal-entries retrieve <journalEntryId>` | `GET /organizations/{id}/journal-entries/{journalEntryId}` | Get a journal entry |
| `myle journal-lines list` | `GET /organizations/{id}/journal-lines` | List the journal lines |
| `myle fiscal-years list` | `GET /organizations/{id}/fiscal-years` | List the fiscal years |
| `myle fiscal-years retrieve <fiscalYearId>` | `GET /organizations/{id}/fiscal-years/{fiscalYearId}` | Get a fiscal year |
| `myle reports get-trial-balance` | `GET /organizations/{id}/reports/trial-balance` | Get the trial balance |
| `myle reports get-general-ledger` | `GET /organizations/{id}/reports/general-ledger` | Get the general ledger of an account |
| `myle reports get-financial-statements` | `GET /organizations/{id}/reports/financial-statements` | Get the financial statements |
| `myle reports get-vat-return` | `GET /organizations/{id}/reports/vat-return` | Get the VAT return |
| `myle reports get-fec` | `GET /organizations/{id}/reports/fec` | Get the FEC |
| `myle reports get-ledger-integrity` | `GET /organizations/{id}/reports/ledger-integrity` | Check the ledger's integrity |
| `myle reports get-invoice-accounting-export` | `GET /organizations/{id}/reports/invoice-accounting-export` | Export a period's invoices for an accounting software |
| `myle vat-declarations list` | `GET /organizations/{id}/vat-declarations` | List a year's VAT declarations |
| `myle vat-declarations retrieve <vatDeclarationId>` | `GET /organizations/{id}/vat-declarations/{vatDeclarationId}` | Get a VAT declaration |
| `myle vat-declarations get-box-sources <vatDeclarationId>` | `GET /organizations/{id}/vat-declarations/{vatDeclarationId}/box-sources` | Get the lines behind a box of a VAT declaration |
| `myle journal-attachments upload` | `POST /organizations/{id}/journal-attachments` | Upload a file to the logbook |
| `myle journal-attachments delete <journalAttachmentId>` | `DELETE /organizations/{id}/journal-attachments/{journalAttachmentId}` | Cancel an upload |
| `myle journal-attachments get-transcript <journalAttachmentId>` | `GET /organizations/{id}/journal-attachments/{journalAttachmentId}/transcript` | Read the transcript of a voice note |
| `myle journal-attachments request-transcript <journalAttachmentId>` | `POST /organizations/{id}/journal-attachments/{journalAttachmentId}/transcript` | Transcribe a voice note |
| `myle journal-attachments rotate <journalAttachmentId>` | `POST /organizations/{id}/journal-attachments/{journalAttachmentId}/rotate` | Rotate a photo of a note |
| `myle chat-channels list` | `GET /organizations/{id}/chat-channels` | List the organization's channels |
| `myle chat-channels create` | `POST /organizations/{id}/chat-channels` | Create a channel |
| `myle chat-document-references list` | `GET /organizations/{id}/chat-document-references` | Search the documents a message may refer to |
| `myle presence-resource get-organization` | `GET /organizations/{id}/presence` | Get who is there in an organization |

## Development

```sh
cd ../rust && cargo test -p myle-cli && cargo clippy -p myle-cli --all-targets -- -D warnings
```
