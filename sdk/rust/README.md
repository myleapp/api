# myle (Rust)

The official Rust SDK of the [Myle API](https://developers.myleapp.fr): an async client on reqwest (rustls),
serde models, a builder per call, one `Error` variant per error code, auto-pagination as a `Stream`,
idempotent retries, `ETag` / `If-Match`. Generated from the API's OpenAPI document by `sdk/generator`
(Apache-2.0). The `myle` command-line tool is built on it (`../cli`).

SDK version `0.5.0`, built against `Myle-API-Version: 2026-11-21`. Rust ≥ 1.89 (edition 2024), Tokio.

```sh
cargo add myle
cargo add tokio --features macros,rt-multi-thread
```

## Quick start

```rust
use myle::{Myle, ArticleStatus};

#[tokio::main]
async fn main() -> Result<(), myle::Error> {
    let myle = Myle::from_env(); // MYLE_API_KEY; or Myle::new("…")
    let me = myle.me().get().send().await?;
    println!("{} {}", me.first_name, me.last_name);

    let org = myle.organization("organization_…");
    let mut articles = org.articles().list().status(ArticleStatus::Active).stream();
    while let Some(article) = articles.next().await {
        let article = article?;
        println!("{} {}", article.number, article.name);
    }

    let article = org.articles().create().number("A0012").name("Foin de prairie").vat_rate("5.5").send().await?;
    org.articles().update(&article.id).name("Foin de luzerne").if_match(&article).send().await?;
    Ok(())
}
```

## The client

```rust
let myle = myle::Myle::builder()
    .api_key("…")                       // default: MYLE_API_KEY (an organization or a user key, opaque)
    .api_version("2026-11-21")            // the Myle-API-Version sent; default: this SDK's
    .base_url("https://api.myleapp.fr")  // default: MYLE_BASE_URL, else this
    .max_retries(2)                      // network errors, 429 and 5xx (when safe to repeat)
    .timeout(Duration::from_secs(60))    // per attempt, body included; .no_timeout() for none
    .accept_language("fr")              // the language of error messages; English by default
    .on_deprecation(|n| eprintln!("{n:?}")) // once per operation served with an older behavior
    .build()?;
```

**An expiring credential.** Instead of `api_key`, `.token_provider(p)` takes a `myle::TokenProvider`: `token()`
gives the current access token and `refresh(rejected)` a new one (both return a boxed future, no `async-trait`).
On a `401` the client refreshes once and repeats the call once, with the same `Idempotency-Key`; a second `401` is
the error. `api_key` and `token_provider` are exclusive.

**Fixed headers and your own HTTP client.** `.header("X-MyleApp-Version", "1.2.3")` sends that header with
every call (any name and value; a call's own `.header()` wins); `.http_client(reqwest::Client)` sends through
your client (proxy, certificates, pool, user agent).

Resources follow the API's paths: `myle.organization(id).articles()` is `/organizations/{id}/articles`,
`myle.me()` is `/me`. A method takes the ids of its path, then returns the call's builder: one setter per
body member and filter in snake_case (`vat_rate`, `updated_after`; required ones are checked before
sending), `idempotency_key` / `if_match` where the operation takes them, the options (`timeout`,
`max_retries`, `header`, `accept_language`), then `.send().await`. A member never set is not sent; in a
merge patch, `clear_<member>()` sends `null` and clears it. Resources come back as a `Response<T>`:
it dereferences to the struct (snake_case members, unknown ones in `extra`) and carries `etag()` and
`info()` (status, headers, `request_id()`).

Any other path: `myle.request(Method::GET, "/organizations/…/articles").query("limit", "3").send().await?`,
with the same key, headers, idempotency and retries.

## Lists

```rust
let page = org.articles().list().limit(100).send().await?;   // one Page: data, next_cursor, has_more()
let next = page.next_page().await?;                          // Option<Page>

let mut companies = org.companies().list().q("gaec").stream(); // a Stream following nextCursor
while let Some(company) = companies.next().await { println!("{}", company?.name); }
let everything = org.articles().list().stream().to_vec(Some(1000)).await?;
```

`Paginator` implements `futures_core::Stream` (re-exported as `myle::Stream`) for `StreamExt` users.

## Files

An operation that answers a file (a PDF…) has a method of its own whose `send()` gives a `FileDownload`:
`bytes` (as received), `file_name` (from `Content-Disposition`, or `None`), `content_type`, `info`, and
`save(path)`. It is never parsed nor typed as the JSON resource; errors are the same `Error` as for any call.

```rust
let myle = myle::Myle::from_env();
let pdf = myle.organization("organization_…").invoices().download_pdf("invoice_…")
    .format(myle::models::InvoiceFormat::Facturx)
    .send()
    .await?;
pdf.save(pdf.file_name.as_deref().unwrap_or("invoice.pdf"))?;
```

## Errors

Every error answer of the API is the `Error` variant of its code, holding an `ApiError` whose `context`
is typed by the code (`ApiError<CoreConflictContext>`); it dereferences to the status, code, message
(French or English: never parse it) and `request_id`, what support asks for. A code this SDK does not
know is `Error::Api`; `status_class()` tells the class of any status (`Conflict`, `NotFound`…). A network
failure is `Error::Connection` / `Error::Timeout`; a call not sent (no key, a required member missing) is
`Error::InvalidRequest`.

```rust
match org.articles().create().number("A0012").name("Foin").vat_rate("5.5").send().await {
    Ok(article) => println!("{}", article.id),
    Err(myle::Error::CoreConflict(e)) => println!("number taken: {}", e.context.name),
    Err(e) => println!("{:?} {:?} {e} {:?}", e.status(), e.code(), e.request_id()),
}
```

| Code | Status | Variant |
|---|---|---|
| `core.bad-request` | 400 | `Error::CoreBadRequest` |
| `core.api-version-unsupported` | — | `Error::CoreApiVersionUnsupported` |
| `core.module-required` | 402 | `Error::CoreModuleRequired` |
| `core.subscription-required` | 402 | `Error::CoreSubscriptionRequired` |
| `core.plan-limit-reached` | 402 | `Error::CorePlanLimitReached` |
| `core.not-found` | 404 | `Error::CoreNotFound` |
| `core.method-not-allowed` | 405 | `Error::CoreMethodNotAllowed` |
| `core.not-acceptable` | 406 | `Error::CoreNotAcceptable` |
| `core.conflict` | 409 | `Error::CoreConflict` |
| `core.precondition-failed` | 412 | `Error::CorePreconditionFailed` |
| `core.payload-too-large` | 413 | `Error::CorePayloadTooLarge` |
| `core.unsupported-media-type` | 415 | `Error::CoreUnsupportedMediaType` |
| `core.validation-failed` | 422 | `Error::CoreValidationFailed` |
| `core.idempotency-key-reused` | 422 | `Error::CoreIdempotencyKeyReused` |
| `core.idempotency-key-in-use` | 409 | `Error::CoreIdempotencyKeyInUse` |
| `core.rate-limited` | 429 | `Error::CoreRateLimited` |
| `core.internal-error` | 500 | `Error::CoreInternal` |
| `core.bad-gateway` | 502 | `Error::CoreBadGateway` |
| `core.unavailable` | 503 | `Error::CoreUnavailable` |
| `auth.credential.missing` | 401 | `Error::AuthCredentialMissing` |
| `auth.credential.invalid` | 401 | `Error::AuthCredentialInvalid` |
| `auth.credential.expired` | 401 | `Error::AuthCredentialExpired` |
| `auth.credential.revoked` | 401 | `Error::AuthCredentialRevoked` |
| `auth.right.missing` | 403 | `Error::AuthRightMissing` |
| `auth.email.unconfirmed` | 403 | `Error::AuthEmailUnconfirmed` |
| `auth.session.refused` | 403 | `Error::AuthSessionRefused` |
| `auth.api-key.organization-not-allowed` | 403 | `Error::AuthApiKeyOrganizationNotAllowed` |
| `auth.session.required` | 403 | `Error::AuthSessionRequired` |
| `auth.step-up.required` | 403 | `Error::AuthStepUpRequired` |
| `auth.api-key.limit-reached` | 409 | `Error::AuthApiKeyLimitReached` |
| `articles.barcode.duplicate` | 409 | `Error::ArticleBarcodeDuplicate` |
| `articles.barcode.outside-company-prefix` | 422 | `Error::ArticleBarcodeOutsideCompanyPrefix` |
| `crm.company.identifier-required` | 422 | `Error::CrmCompanyIdentifierRequired` |
| `crm.company.invalid-identifier` | 422 | `Error::CrmCompanyInvalidIdentifier` |
| `crm.company.invalid-siret` | 422 | `Error::CrmCompanyInvalidSiret` |
| `crm.company.accounting-number-taken` | 409 | `Error::CrmCompanyAccountingNumberTaken` |
| `crm.postal-address.referenced` | 409 | `Error::CrmPostalAddressReferenced` |
| `billing.invoice.not-a-draft` | 409 | `Error::BillingInvoiceNotADraft` |
| `billing.invoice.stripe-imported` | 409 | `Error::BillingInvoiceStripeImported` |
| `billing.invoice.foreign-article` | 422 | `Error::BillingInvoiceForeignArticle` |
| `billing.invoice.out-of-scope-reference` | 422 | `Error::BillingInvoiceOutOfScopeReference` |
| `billing.invoice.partial-credit-note` | 409 | `Error::BillingInvoicePartialCreditNote` |
| `billing.invoice.facturx-unavailable` | 409 | `Error::BillingInvoiceFacturxUnavailable` |
| `billing.invoice.not-payable` | 409 | `Error::BillingInvoiceNotPayable` |
| `billing.invoice.already-paid` | 409 | `Error::BillingInvoiceAlreadyPaid` |
| `billing.invoice.credit-note-linked` | 409 | `Error::BillingInvoiceCreditNoteLinked` |
| `billing.payment.not-removable` | 409 | `Error::BillingPaymentNotRemovable` |
| `billing.payment.stripe-collected` | 409 | `Error::BillingPaymentStripeCollected` |
| `billing.invoice.not-creditable` | 409 | `Error::BillingInvoiceNotCreditable` |
| `billing.invoice.already-credited` | 409 | `Error::BillingInvoiceAlreadyCredited` |
| `billing.invoice.deposit-deducted` | 409 | `Error::BillingInvoiceDepositDeducted` |
| `billing.invoice.einvoice-required` | 409 | `Error::BillingInvoiceEinvoiceRequired` |
| `billing.invoice.recipient-unsubscribed` | — | `Error::BillingInvoiceRecipientUnsubscribed` |
| `billing.invoice.transition-refused` | 409 | `Error::BillingInvoiceTransitionRefused` |
| `billing.invoice.generated-credit-note` | 409 | `Error::BillingInvoiceGeneratedCreditNote` |
| `billing.invoice.not-editable` | 409 | `Error::BillingInvoiceNotEditable` |
| `billing.invoice.not-reinvoiceable` | 409 | `Error::BillingInvoiceNotReinvoiceable` |
| `billing.invoice.already-reinvoiced` | 409 | `Error::BillingInvoiceAlreadyReinvoiced` |
| `billing.invoice.not-a-credit-note` | 409 | `Error::BillingInvoiceNotACreditNote` |
| `billing.invoice.correction-fixed` | 409 | `Error::BillingInvoiceCorrectionFixed` |
| `billing.invoice.not-correctable` | 409 | `Error::BillingInvoiceNotCorrectable` |
| `billing.invoice.not-duplicable` | — | `Error::BillingInvoiceNotDuplicable` |
| `billing.invoice.reinvoice-skipped` | — | `Error::BillingInvoiceReinvoiceSkipped` |
| `billing.invoice.reinvoice-conflict` | — | `Error::BillingInvoiceReinvoiceConflict` |
| `quotations.quotation.transition-refused` | 409 | `Error::QuotationQuotationTransitionRefused` |
| `quotations.quotation.not-extendable` | 409 | `Error::QuotationQuotationNotExtendable` |
| `quotations.quotation.converted` | 409 | `Error::QuotationQuotationConverted` |
| `quotations.quotation.already-invoiced` | 409 | `Error::QuotationQuotationAlreadyInvoiced` |
| `quotations.quotation.has-deposits` | 409 | `Error::QuotationQuotationHasDeposits` |
| `quotations.quotation.not-editable` | 409 | `Error::QuotationQuotationNotEditable` |
| `quotations.quotation.foreign-article` | 422 | `Error::QuotationQuotationForeignArticle` |
| `quotations.quotation.out-of-scope-reference` | 422 | `Error::QuotationQuotationOutOfScopeReference` |
| `quotations.quotation.recipient-unsubscribed` | — | `Error::QuotationQuotationRecipientUnsubscribed` |
| `orders.order.transition-refused` | 409 | `Error::OrderOrderTransitionRefused` |
| `orders.order.not-deletable` | 409 | `Error::OrderOrderNotDeletable` |
| `orders.order.not-editable` | 409 | `Error::OrderOrderNotEditable` |
| `orders.order.foreign-article` | 422 | `Error::OrderOrderForeignArticle` |
| `orders.order.out-of-scope-reference` | 422 | `Error::OrderOrderOutOfScopeReference` |
| `orders.order.already-invoiced` | 409 | `Error::OrderOrderAlreadyInvoiced` |
| `orders.order.has-deposits` | 409 | `Error::OrderOrderHasDeposits` |
| `orders.order.shop-billed` | 409 | `Error::OrderOrderShopBilled` |
| `orders.order.recipient-unsubscribed` | — | `Error::OrderOrderRecipientUnsubscribed` |
| `delivery-notes.delivery-note.not-deletable` | 409 | `Error::DeliveryNoteDeliveryNoteNotDeletable` |
| `delivery-notes.delivery-note.not-editable` | 409 | `Error::DeliveryNoteDeliveryNoteNotEditable` |
| `delivery-notes.delivery-note.foreign-article` | 422 | `Error::DeliveryNoteDeliveryNoteForeignArticle` |
| `delivery-notes.delivery-note.out-of-scope-reference` | 422 | `Error::DeliveryNoteDeliveryNoteOutOfScopeReference` |
| `delivery-notes.delivery-note.already-invoiced` | 409 | `Error::DeliveryNoteDeliveryNoteAlreadyInvoiced` |
| `delivery-notes.delivery-note.billed-with-order` | 409 | `Error::DeliveryNoteDeliveryNoteBilledWithOrder` |
| `delivery-notes.delivery-note.deposit-draft-pending` | 409 | `Error::DeliveryNoteDeliveryNoteDepositDraftPending` |
| `delivery-notes.delivery-note.recipient-unsubscribed` | — | `Error::DeliveryNoteDeliveryNoteRecipientUnsubscribed` |
| `delivery-notes.delivery-note.lot-blocked` | 409 | `Error::DeliveryNoteDeliveryNoteLotBlocked` |
| `expenses.expense.already-booked` | 409 | `Error::ExpenseExpenseAlreadyBooked` |
| `expenses.expense.refused` | 409 | `Error::ExpenseExpenseRefused` |
| `expenses.expense.changed` | 409 | `Error::ExpenseExpenseChanged` |
| `expenses.expense.amount-mismatch` | 422 | `Error::ExpenseExpenseAmountMismatch` |
| `expenses.expense.missing-total` | 422 | `Error::ExpenseExpenseMissingTotal` |
| `expenses.expense.missing-euro-total` | 422 | `Error::ExpenseExpenseMissingEuroTotal` |
| `expenses.expense.reverse-charge-with-vat` | 422 | `Error::ExpenseExpenseReverseChargeWithVat` |
| `expenses.expense.vat-justification-missing` | 422 | `Error::ExpenseExpenseVatJustificationMissing` |
| `expenses.expense.duplicate-einvoice` | 409 | `Error::ExpenseExpenseDuplicateEinvoice` |
| `expenses.expense.not-bookable` | 422 | `Error::ExpenseExpenseNotBookable` |
| `expenses.expense.reimbursed` | 409 | `Error::ExpenseExpenseReimbursed` |
| `expenses.expense.retained` | 409 | `Error::ExpenseExpenseRetained` |
| `expenses.expense.duplicate` | 409 | `Error::ExpenseExpenseDuplicate` |
| `expenses.expense.type-not-allowed` | 415 | `Error::ExpenseExpenseTypeNotAllowed` |
| `expenses.expense.no-document` | 404 | `Error::ExpenseExpenseNoDocument` |
| `expenses.expense.not-rotatable` | 415 | `Error::ExpenseExpenseNotRotatable` |
| `expenses.expense.image-too-large` | 413 | `Error::ExpenseExpenseImageTooLarge` |
| `expenses.expense.shared-demo-asset` | 409 | `Error::ExpenseExpenseSharedDemoAsset` |
| `expenses.reimbursement.plan-changed` | 409 | `Error::ExpenseReimbursementPlanChanged` |
| `expenses.reimbursement.claimant-account` | 422 | `Error::ExpenseReimbursementClaimantAccount` |
| `expenses.reimbursement.payer-account` | 422 | `Error::ExpenseReimbursementPayerAccount` |
| `expenses.reimbursement.bank-matched` | 409 | `Error::ExpenseReimbursementBankMatched` |
| `expenses.mileage.trip-claimed` | 409 | `Error::ExpenseMileageTripClaimed` |
| `expenses.mileage.nothing-to-claim` | 409 | `Error::ExpenseMileageNothingToClaim` |
| `expenses.mileage.nothing-to-regularize` | 409 | `Error::ExpenseMileageNothingToRegularize` |
| `expenses.mileage.changed` | 409 | `Error::ExpenseMileageChanged` |
| `expenses.inbound-mail.disabled` | 404 | `Error::ExpenseInboundMailDisabled` |
| `journal.journal-note.not-author` | 403 | `Error::JournalJournalNoteNotAuthor` |
| `journal.journal-note.empty` | 422 | `Error::JournalJournalNoteEmpty` |
| `journal.journal-note.source-deleted` | 409 | `Error::JournalJournalNoteSourceDeleted` |
| `journal.journal-note.source-ephemeral` | 409 | `Error::JournalJournalNoteSourceEphemeral` |
| `journal.journal-note.too-many-tags` | 422 | `Error::JournalJournalNoteTooManyTags` |
| `journal.reaction.invalid-emoji` | 422 | `Error::JournalReactionInvalidEmoji` |
| `journal.attachment.type-not-allowed` | 415 | `Error::JournalAttachmentTypeNotAllowed` |
| `journal.attachment.file-too-large` | 413 | `Error::JournalAttachmentFileTooLarge` |
| `journal.attachment.storage-quota-exceeded` | 413 | `Error::JournalAttachmentStorageQuotaExceeded` |
| `journal.attachment.demo-read-only` | 403 | `Error::JournalAttachmentDemoReadOnly` |
| `journal.attachment.not-audio` | 422 | `Error::JournalAttachmentNotAudio` |
| `journal.attachment.expired` | 410 | `Error::JournalAttachmentExpired` |
| `journal.attachment.no-transcript` | 404 | `Error::JournalAttachmentNoTranscript` |
| `journal.attachment.not-note-author` | 403 | `Error::JournalAttachmentNotNoteAuthor` |
| `journal.attachment.not-rotatable` | 415 | `Error::JournalAttachmentNotRotatable` |
| `journal.attachment.image-too-large` | 413 | `Error::JournalAttachmentImageTooLarge` |
| `journal.attachment.shared-demo-asset` | 409 | `Error::JournalAttachmentSharedDemoAsset` |
| `journal.attachment.changed` | 409 | `Error::JournalAttachmentChanged` |
| `chat.channel.access-required` | 403 | `Error::ChatChannelAccessRequired` |
| `chat.channel.join-required` | 403 | `Error::ChatChannelJoinRequired` |
| `chat.channel.admin-required` | 403 | `Error::ChatChannelAdminRequired` |
| `chat.channel.default-channel` | 409 | `Error::ChatChannelDefaultChannel` |
| `chat.channel.name-taken` | 409 | `Error::ChatChannelNameTaken` |
| `chat.channel.archived` | 409 | `Error::ChatChannelArchived` |
| `chat.message.not-sender` | 403 | `Error::ChatMessageNotSender` |
| `chat.message.system-message` | 409 | `Error::ChatMessageSystemMessage` |
| `chat.message.deleted` | 409 | `Error::ChatMessageDeleted` |
| `chat.message.edit-window-expired` | 409 | `Error::ChatMessageEditWindowExpired` |
| `chat.message.empty` | 422 | `Error::ChatMessageEmpty` |
| `chat.message.consigned-in-journal` | 409 | `Error::ChatMessageConsignedInJournal` |
| `chat.message.own-message` | 422 | `Error::ChatMessageOwnMessage` |
| `chat.reaction.invalid-emoji` | 422 | `Error::ChatReactionInvalidEmoji` |
| `chat.block.self` | 422 | `Error::ChatBlockSelf` |
| `chat.attachment.type-not-allowed` | 415 | `Error::ChatAttachmentTypeNotAllowed` |
| `chat.attachment.file-too-large` | 413 | `Error::ChatAttachmentFileTooLarge` |
| `chat.attachment.storage-quota-exceeded` | 413 | `Error::ChatAttachmentStorageQuotaExceeded` |
| `chat.attachment.demo-read-only` | 403 | `Error::ChatAttachmentDemoReadOnly` |
| `chat.attachment.not-audio` | 422 | `Error::ChatAttachmentNotAudio` |
| `chat.attachment.expired` | 410 | `Error::ChatAttachmentExpired` |
| `chat.attachment.no-transcript` | 404 | `Error::ChatAttachmentNoTranscript` |
| `chat.attachment.not-sender` | 403 | `Error::ChatAttachmentNotSender` |
| `chat.attachment.not-rotatable` | 415 | `Error::ChatAttachmentNotRotatable` |
| `chat.attachment.image-too-large` | 413 | `Error::ChatAttachmentImageTooLarge` |
| `chat.attachment.shared-demo-asset` | 409 | `Error::ChatAttachmentSharedDemoAsset` |
| `chat.attachment.changed` | 409 | `Error::ChatAttachmentChanged` |
| `accounting.ledger.tag-scoped` | 403 | `Error::AccountingLedgerTagScoped` |
| `accounting.ledger.incomplete` | 409 | `Error::AccountingLedgerIncomplete` |
| `accounting.report.period-spans-fiscal-years` | 422 | `Error::AccountingReportPeriodSpansFiscalYears` |
| `accounting.report.too-large` | 422 | `Error::AccountingReportTooLarge` |
| `einvoicing.organization.paid-plan-required` | 402 | `Error::EinvoicingOrganizationPaidPlanRequired` |
| `einvoicing.organization.not-subject` | 409 | `Error::EinvoicingOrganizationNotSubject` |
| `einvoicing.connection.not-connected` | 409 | `Error::EinvoicingConnectionNotConnected` |
| `einvoicing.routing-address.not-published` | 422 | `Error::EinvoicingRoutingAddressNotPublished` |
| `einvoicing.einvoice.not-eligible` | 409 | `Error::EinvoicingEinvoiceNotEligible` |
| `einvoicing.einvoice.not-retryable` | 409 | `Error::EinvoicingEinvoiceNotRetryable` |
| `einvoicing.einvoice.credit-note-reference-missing` | 409 | `Error::EinvoicingEinvoiceCreditNoteReferenceMissing` |
| `einvoicing.incoming-einvoice.already-settled` | 409 | `Error::EinvoicingIncomingEinvoiceAlreadySettled` |
| `einvoicing.incoming-einvoice.not-on-platform` | 409 | `Error::EinvoicingIncomingEinvoiceNotOnPlatform` |
| `einvoicing.incoming-einvoice.not-accepted` | 409 | `Error::EinvoicingIncomingEinvoiceNotAccepted` |
| `payments.account.not-connected` | 409 | `Error::PaymentAccountNotConnected` |
| `payments.account.demo` | 409 | `Error::PaymentAccountDemo` |
| `payments.account.suspended` | 409 | `Error::PaymentAccountSuspended` |
| `payments.collection.disabled` | 409 | `Error::PaymentCollectionDisabled` |
| `payments.collection.paused` | 409 | `Error::PaymentCollectionPaused` |
| `payments.plan.collection-required` | 402 | `Error::PaymentPlanCollectionRequired` |
| `payments.mandate.missing` | 409 | `Error::PaymentMandateMissing` |
| `payments.mandate.foreign-iban` | 409 | `Error::PaymentMandateForeignIban` |
| `payments.mandate.invitations-throttled` | 429 | `Error::PaymentMandateInvitationsThrottled` |
| `payments.debit.not-debitable` | 409 | `Error::PaymentDebitNotDebitable` |
| `payments.debit.nothing-due` | 409 | `Error::PaymentDebitNothingDue` |
| `payments.debit.below-minimum` | 409 | `Error::PaymentDebitBelowMinimum` |
| `payments.debit.above-maximum` | 409 | `Error::PaymentDebitAboveMaximum` |
| `payments.debit.quota-reached` | 409 | `Error::PaymentDebitQuotaReached` |
| `payments.refund.nothing-to-refund` | 409 | `Error::PaymentRefundNothingToRefund` |

## Idempotency, retries, concurrency

- Operations that accept `Idempotency-Key` get one generated per call, reused by its retries: a create
  retried after a network error never creates twice. `.idempotency_key(…)` chooses it;
  `response.info().idempotent_replayed()` tells a replay.
- Retries (`max_retries`, 2 by default): network errors and 5xx when the call is safe to repeat (`GET`, `PUT`,
  `DELETE`, or a write with an idempotency key); 429 always, after `Retry-After` (not above 60 s: the error
  is returned with `retry_after()`); backoff with jitter otherwise.
- Every single resource comes with its `etag()`. Pass the resource (`&article`), or its etag, to
  `.if_match(…)` on `update` / `delete`: if someone changed it since, the call fails with
  `Error::CorePreconditionFailed` (412) and changes nothing.

## Versioning

Each release pins the contract date it was generated against (`API_VERSION`, `2026-11-21` here) and sends
it as `Myle-API-Version`: an API change never changes what this code receives. When the API answers an
operation with an older behavior (`Deprecation`, `Sunset`), `on_deprecation` is called once per operation
(a warning on stderr by default; `no_deprecation_notice()` silences it).

## Development

```sh
cargo test --workspace          # the SDK against the local mock (tests/fixtures), the CLI's tests
cargo clippy --workspace --all-targets -- -D warnings
RUSTDOCFLAGS=-Dwarnings cargo doc --no-deps -p myle
```

## Methods

### `myle.rights()`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /rights` | List the rights |

### `myle.articles()`

| Method | HTTP | Summary |
|---|---|---|
| `search()` | `GET /articles` | Search the articles across organizations |

### `myle.companies()`

| Method | HTTP | Summary |
|---|---|---|
| `search()` | `GET /companies` | Search the companies across organizations |

### `myle.invoices()`

| Method | HTTP | Summary |
|---|---|---|
| `search()` | `GET /invoices` | Search the invoices across organizations |

### `myle.quotations()`

| Method | HTTP | Summary |
|---|---|---|
| `search()` | `GET /quotations` | Search the quotations across organizations |

### `myle.orders()`

| Method | HTTP | Summary |
|---|---|---|
| `search()` | `GET /orders` | Search the orders across organizations |

### `myle.delivery_notes()`

| Method | HTTP | Summary |
|---|---|---|
| `search()` | `GET /delivery-notes` | Search the delivery notes across organizations |

### `myle.me()`

| Method | HTTP | Summary |
|---|---|---|
| `get()` | `GET /me` | Get the signed-in user |

### `myle.me().api_keys()`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /me/api-keys` | List my API keys |
| `create()` | `POST /me/api-keys` | Create a user key |
| `get(api_key_id)` | `GET /me/api-keys/{apiKeyId}` | Get one of my API keys |
| `revoke(api_key_id)` | `DELETE /me/api-keys/{apiKeyId}` | Revoke one of my API keys |
| `update(api_key_id)` | `PATCH /me/api-keys/{apiKeyId}` | Change one of my API keys |
| `rotate(api_key_id)` | `POST /me/api-keys/{apiKeyId}/rotate` | Rotate one of my API keys |

### `myle.me().journal()`

| Method | HTTP | Summary |
|---|---|---|
| `get_unread_summary()` | `GET /me/journal/unread-summary` | Count what the caller has not read in the journals |

### `myle.me().chat()`

| Method | HTTP | Summary |
|---|---|---|
| `get_me_unread_summary()` | `GET /me/chat/unread-summary` | Count what the caller has not read in the discussions |
| `get_me_inbox()` | `GET /me/chat/inbox` | Get what is waiting for the caller |

### `myle.me().chat().blocked_users()`

| Method | HTTP | Summary |
|---|---|---|
| `get_me()` | `GET /me/chat/blocked-users` | List the people the caller blocked |
| `block_chat_user(user_id)` | `PUT /me/chat/blocked-users/{userId}` | Block a person |
| `unblock_chat_user(user_id)` | `DELETE /me/chat/blocked-users/{userId}` | Unblock a person |

### `myle.me().chat_messages()`

| Method | HTTP | Summary |
|---|---|---|
| `get_me()` | `GET /me/chat-messages` | Search the messages of all the caller's channels |

### `myle.me().chat_channels()`

| Method | HTTP | Summary |
|---|---|---|
| `get_me()` | `GET /me/chat-channels` | List the caller's channels |
| `get_me_chat_channel(chat_channel_id)` | `GET /me/chat-channels/{chatChannelId}` | Get a channel |
| `update_me(chat_channel_id)` | `PATCH /me/chat-channels/{chatChannelId}` | Edit a channel |
| `archive(chat_channel_id)` | `POST /me/chat-channels/{chatChannelId}/archive` | Archive a channel |
| `unarchive(chat_channel_id)` | `POST /me/chat-channels/{chatChannelId}/unarchive` | Restore an archived channel |
| `join(chat_channel_id)` | `POST /me/chat-channels/{chatChannelId}/join` | Join a public channel |
| `leave(chat_channel_id)` | `POST /me/chat-channels/{chatChannelId}/leave` | Leave a channel |
| `set_notification_level(chat_channel_id)` | `PUT /me/chat-channels/{chatChannelId}/notification-level` | Set the notification level of a channel |
| `mark_read(chat_channel_id)` | `POST /me/chat-channels/{chatChannelId}/mark-read` | Mark a channel read |
| `signal_chat_typing(chat_channel_id)` | `POST /me/chat-channels/{chatChannelId}/typing` | Say the caller is typing in a channel |

### `myle.me().chat_channels().members()`

| Method | HTTP | Summary |
|---|---|---|
| `add(chat_channel_id, user_id)` | `PUT /me/chat-channels/{chatChannelId}/members/{userId}` | Add a member to a channel |
| `remove(chat_channel_id, user_id)` | `DELETE /me/chat-channels/{chatChannelId}/members/{userId}` | Remove a member from a channel |

### `myle.me().chat_channels().read_receipts()`

| Method | HTTP | Summary |
|---|---|---|
| `list(chat_channel_id)` | `GET /me/chat-channels/{chatChannelId}/read-receipts` | List who has read a channel |

### `myle.me().chat_channels().activity()`

| Method | HTTP | Summary |
|---|---|---|
| `list(chat_channel_id)` | `GET /me/chat-channels/{chatChannelId}/activity` | Count the messages per day |

### `myle.me().chat_channels().messages()`

| Method | HTTP | Summary |
|---|---|---|
| `list_chat(chat_channel_id)` | `GET /me/chat-channels/{chatChannelId}/messages` | List a channel's messages |
| `create_chat(chat_channel_id)` | `POST /me/chat-channels/{chatChannelId}/messages` | Write a message |
| `get_chat(chat_channel_id, chat_message_id)` | `GET /me/chat-channels/{chatChannelId}/messages/{chatMessageId}` | Get a message |
| `delete_chat(chat_channel_id, chat_message_id)` | `DELETE /me/chat-channels/{chatChannelId}/messages/{chatMessageId}` | Delete a message |
| `update_chat(chat_channel_id, chat_message_id)` | `PATCH /me/chat-channels/{chatChannelId}/messages/{chatMessageId}` | Edit a message |
| `report_chat(chat_channel_id, chat_message_id)` | `POST /me/chat-channels/{chatChannelId}/messages/{chatMessageId}/report` | Report a message |
| `get_chat_link_preview(chat_channel_id, chat_message_id)` | `GET /me/chat-channels/{chatChannelId}/messages/{chatMessageId}/link-preview` | Get the card of a link in a message |
| `get_chat_thread(chat_channel_id, chat_message_id)` | `GET /me/chat-channels/{chatChannelId}/messages/{chatMessageId}/thread` | Get a thread |
| `follow_chat_thread(chat_channel_id, chat_message_id)` | `POST /me/chat-channels/{chatChannelId}/messages/{chatMessageId}/follow-thread` | Follow a thread |
| `unfollow_chat_thread(chat_channel_id, chat_message_id)` | `POST /me/chat-channels/{chatChannelId}/messages/{chatMessageId}/unfollow-thread` | Stop following a thread |
| `mark_chat_thread_read(chat_channel_id, chat_message_id)` | `POST /me/chat-channels/{chatChannelId}/messages/{chatMessageId}/mark-thread-read` | Mark a thread read |

### `myle.me().chat_channels().messages().reactions()`

| Method | HTTP | Summary |
|---|---|---|
| `add_chat_message(chat_channel_id, chat_message_id, reaction_id)` | `PUT /me/chat-channels/{chatChannelId}/messages/{chatMessageId}/reactions/{reactionId}` | React to a message |
| `remove_chat_message(chat_channel_id, chat_message_id, reaction_id)` | `DELETE /me/chat-channels/{chatChannelId}/messages/{chatMessageId}/reactions/{reactionId}` | Take back a reaction to a message |

### `myle.me().chat_channels().attachments()`

| Method | HTTP | Summary |
|---|---|---|
| `upload_chat(chat_channel_id)` | `POST /me/chat-channels/{chatChannelId}/attachments` | Upload a file to a channel |
| `delete_chat(chat_channel_id, chat_attachment_id)` | `DELETE /me/chat-channels/{chatChannelId}/attachments/{chatAttachmentId}` | Cancel an upload |
| `get_chat_transcript(chat_channel_id, chat_attachment_id)` | `GET /me/chat-channels/{chatChannelId}/attachments/{chatAttachmentId}/transcript` | Read the transcript of a voice note |
| `request_chat_transcript(chat_channel_id, chat_attachment_id)` | `POST /me/chat-channels/{chatChannelId}/attachments/{chatAttachmentId}/transcript` | Transcribe a voice note |
| `rotate_chat(chat_channel_id, chat_attachment_id)` | `POST /me/chat-channels/{chatChannelId}/attachments/{chatAttachmentId}/rotate` | Rotate a photo of a message |

### `myle.me().presence()`

| Method | HTTP | Summary |
|---|---|---|
| `set_me()` | `PUT /me/presence` | Declare a device's presence |
| `get_me_settings()` | `GET /me/presence/settings` | Get the caller's presence settings |
| `update_me_settings()` | `PATCH /me/presence/settings` | Change the caller's presence settings |

### `myle.organization("organization_…")`

| Method | HTTP | Summary |
|---|---|---|
| `get()` | `GET /organizations/{id}` | Get an organization |

### `myle.organization("organization_…").api_keys()`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/api-keys` | List the organization's API keys |
| `create()` | `POST /organizations/{id}/api-keys` | Create an organization key |
| `get(api_key_id)` | `GET /organizations/{id}/api-keys/{apiKeyId}` | Get one of the organization's API keys |
| `revoke(api_key_id)` | `DELETE /organizations/{id}/api-keys/{apiKeyId}` | Revoke one of the organization's API keys |
| `update(api_key_id)` | `PATCH /organizations/{id}/api-keys/{apiKeyId}` | Change one of the organization's API keys |
| `rotate(api_key_id)` | `POST /organizations/{id}/api-keys/{apiKeyId}/rotate` | Rotate one of the organization's API keys |

### `myle.organization("organization_…").articles()`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/articles` | List the articles |
| `create()` | `POST /organizations/{id}/articles` | Create an article |
| `list_tags()` | `GET /organizations/{id}/articles/tags` | List the articles' tags |
| `get(article_id)` | `GET /organizations/{id}/articles/{articleId}` | Get an article |
| `delete(article_id)` | `DELETE /organizations/{id}/articles/{articleId}` | Delete an article |
| `update(article_id)` | `PATCH /organizations/{id}/articles/{articleId}` | Change an article |
| `get_neighbors(article_id)` | `GET /organizations/{id}/articles/{articleId}/neighbors` | Get an article's neighbors in the list |

### `myle.organization("organization_…").articles().barcodes()`

| Method | HTTP | Summary |
|---|---|---|
| `create(article_id)` | `POST /organizations/{id}/articles/{articleId}/barcodes` | Add a barcode to an article |
| `get(article_id, barcode_id)` | `GET /organizations/{id}/articles/{articleId}/barcodes/{barcodeId}` | Get a barcode of an article |
| `delete(article_id, barcode_id)` | `DELETE /organizations/{id}/articles/{articleId}/barcodes/{barcodeId}` | Remove a barcode from an article |
| `update(article_id, barcode_id)` | `PATCH /organizations/{id}/articles/{articleId}/barcodes/{barcodeId}` | Change a barcode of an article |

### `myle.organization("organization_…").companies()`

| Method | HTTP | Summary |
|---|---|---|
| `list_tags()` | `GET /organizations/{id}/companies/tags` | List the companies' tags |
| `get_neighbors(company_id)` | `GET /organizations/{id}/companies/{companyId}/neighbors` | Get a company's neighbors in a list |
| `list()` | `GET /organizations/{id}/companies` | List the companies |
| `create()` | `POST /organizations/{id}/companies` | Create a company |
| `get(company_id)` | `GET /organizations/{id}/companies/{companyId}` | Get a company |
| `delete(company_id)` | `DELETE /organizations/{id}/companies/{companyId}` | Delete a company |
| `update(company_id)` | `PATCH /organizations/{id}/companies/{companyId}` | Change a company |
| `get_einvoicing_routing(company_id)` | `GET /organizations/{id}/companies/{companyId}/einvoicing-routing` | Get a customer's e-invoicing routing |
| `replace_einvoicing_routing(company_id)` | `PUT /organizations/{id}/companies/{companyId}/einvoicing-routing` | Choose a customer's electronic address |
| `get_sepa_mandate(company_id)` | `GET /organizations/{id}/companies/{companyId}/sepa-mandate` | Get a customer's SEPA mandate |

### `myle.organization("organization_…").companies().email_addresses()`

| Method | HTTP | Summary |
|---|---|---|
| `create(company_id)` | `POST /organizations/{id}/companies/{companyId}/email-addresses` | Add an e-mail address to a company |
| `delete(company_id, company_email_address_id)` | `DELETE /organizations/{id}/companies/{companyId}/email-addresses/{companyEmailAddressId}` | Remove an e-mail address from a company |
| `update(company_id, company_email_address_id)` | `PATCH /organizations/{id}/companies/{companyId}/email-addresses/{companyEmailAddressId}` | Change an e-mail address of a company |
| `resubscribe(company_id, company_email_address_id)` | `POST /organizations/{id}/companies/{companyId}/email-addresses/{companyEmailAddressId}/resubscribe` | Subscribe an e-mail address of a company again |

### `myle.organization("organization_…").companies().postal_addresses()`

| Method | HTTP | Summary |
|---|---|---|
| `create(company_id)` | `POST /organizations/{id}/companies/{companyId}/postal-addresses` | Add a postal address to a company |
| `get(company_id, postal_address_id)` | `GET /organizations/{id}/companies/{companyId}/postal-addresses/{postalAddressId}` | Get a postal address of a company |
| `delete(company_id, postal_address_id)` | `DELETE /organizations/{id}/companies/{companyId}/postal-addresses/{postalAddressId}` | Remove a postal address from a company |
| `update(company_id, postal_address_id)` | `PATCH /organizations/{id}/companies/{companyId}/postal-addresses/{postalAddressId}` | Change a postal address of a company |

### `myle.organization("organization_…").companies().sepa_mandate()`

| Method | HTTP | Summary |
|---|---|---|
| `create_invitation(company_id)` | `POST /organizations/{id}/companies/{companyId}/sepa-mandate/invitation` | Invite a customer to sign a SEPA mandate |
| `revoke(company_id)` | `POST /organizations/{id}/companies/{companyId}/sepa-mandate/revoke` | Revoke a customer's SEPA mandate |

### `myle.organization("organization_…").invoices()`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/invoices` | List the invoices |
| `create()` | `POST /organizations/{id}/invoices` | Create a draft invoice |
| `list_tags()` | `GET /organizations/{id}/invoices/tags` | List the invoices' tags |
| `get_eligibility()` | `GET /organizations/{id}/invoices/eligibility` | Count what each batch would act on |
| `get(invoice_id)` | `GET /organizations/{id}/invoices/{invoiceId}` | Get an invoice |
| `download_pdf(invoice_id)` | `GET /organizations/{id}/invoices/{invoiceId}` | Get an invoice as a PDF file |
| `delete(invoice_id)` | `DELETE /organizations/{id}/invoices/{invoiceId}` | Delete a draft invoice |
| `update(invoice_id)` | `PATCH /organizations/{id}/invoices/{invoiceId}` | Change a draft invoice |
| `get_neighbors(invoice_id)` | `GET /organizations/{id}/invoices/{invoiceId}/neighbors` | Get an invoice's neighbors in the list |
| `validate(invoice_id)` | `POST /organizations/{id}/invoices/{invoiceId}/validate` | Validate an invoice |
| `batch_validate()` | `POST /organizations/{id}/invoices/batch-validate` | Validate several invoices |
| `batch_share()` | `POST /organizations/{id}/invoices/batch-share` | Mark several invoices as handed to their customers |
| `batch_create_payments()` | `POST /organizations/{id}/invoices/batch-payments` | Record payments on several invoices |
| `batch_create_credit_notes()` | `POST /organizations/{id}/invoices/batch-credit-notes` | Cancel several invoices with credit notes |
| `batch_duplicate()` | `POST /organizations/{id}/invoices/batch-duplicate` | Duplicate several invoices as drafts |
| `send(invoice_id)` | `POST /organizations/{id}/invoices/{invoiceId}/send` | Send an invoice by e-mail |
| `edit(invoice_id)` | `POST /organizations/{id}/invoices/{invoiceId}/edit` | Change a draft's lines, customer or description |
| `get_editability(invoice_id)` | `GET /organizations/{id}/invoices/{invoiceId}/editability` | Tell whether a draft can still be changed |
| `share(invoice_id)` | `POST /organizations/{id}/invoices/{invoiceId}/share` | Mark an invoice as handed to its customer |
| `mark_lost(invoice_id)` | `POST /organizations/{id}/invoices/{invoiceId}/mark-lost` | Write an invoice off as lost |
| `unpay(invoice_id)` | `POST /organizations/{id}/invoices/{invoiceId}/unpay` | Take an invoice back to unpaid |
| `reinvoice(invoice_id)` | `POST /organizations/{id}/invoices/{invoiceId}/reinvoice` | Re-bill a credit note as a new draft |
| `set_corrected_invoice(invoice_id)` | `POST /organizations/{id}/invoices/{invoiceId}/set-corrected-invoice` | Name the invoice a credit note corrects |
| `get_einvoice(invoice_id)` | `GET /organizations/{id}/invoices/{invoiceId}/einvoice` | Get an invoice's e-invoice |
| `submit_einvoice(invoice_id)` | `POST /organizations/{id}/invoices/{invoiceId}/submit-einvoice` | Submit an invoice through the e-invoicing network |
| `debit(invoice_id)` | `POST /organizations/{id}/invoices/{invoiceId}/debit` | Debit an invoice by SEPA |
| `refund(invoice_id)` | `POST /organizations/{id}/invoices/{invoiceId}/refund` | Refund an invoice's Stripe payments |
| `get_payment_status(invoice_id)` | `GET /organizations/{id}/invoices/{invoiceId}/payment-status` | Get an invoice's payment status |

### `myle.organization("organization_…").invoices().credit_notes()`

| Method | HTTP | Summary |
|---|---|---|
| `create(invoice_id)` | `POST /organizations/{id}/invoices/{invoiceId}/credit-notes` | Cancel an invoice with a credit note |

### `myle.organization("organization_…").invoices().correctable_invoices()`

| Method | HTTP | Summary |
|---|---|---|
| `list(invoice_id)` | `GET /organizations/{id}/invoices/{invoiceId}/correctable-invoices` | List the invoices a credit note can correct |

### `myle.organization("organization_…").invoices().status_history()`

| Method | HTTP | Summary |
|---|---|---|
| `list(invoice_id)` | `GET /organizations/{id}/invoices/{invoiceId}/status-history` | List an invoice's status history |

### `myle.organization("organization_…").invoices().payments()`

| Method | HTTP | Summary |
|---|---|---|
| `list(invoice_id)` | `GET /organizations/{id}/invoices/{invoiceId}/payments` | List an invoice's payments |
| `create(invoice_id)` | `POST /organizations/{id}/invoices/{invoiceId}/payments` | Record a payment on an invoice |
| `get(invoice_id, payment_id)` | `GET /organizations/{id}/invoices/{invoiceId}/payments/{paymentId}` | Get a payment of an invoice |
| `delete(invoice_id, payment_id)` | `DELETE /organizations/{id}/invoices/{invoiceId}/payments/{paymentId}` | Remove a payment of an invoice |

### `myle.organization("organization_…").quotations()`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/quotations` | List the quotations |
| `create()` | `POST /organizations/{id}/quotations` | Create a quotation |
| `list_tags()` | `GET /organizations/{id}/quotations/tags` | List the quotations' tags |
| `get_eligibility()` | `GET /organizations/{id}/quotations/eligibility` | Count what each batch would act on |
| `get(quotation_id)` | `GET /organizations/{id}/quotations/{quotationId}` | Get a quotation |
| `download_pdf(quotation_id)` | `GET /organizations/{id}/quotations/{quotationId}` | Get a quotation as a PDF file |
| `delete(quotation_id)` | `DELETE /organizations/{id}/quotations/{quotationId}` | Delete a quotation |
| `update(quotation_id)` | `PATCH /organizations/{id}/quotations/{quotationId}` | Change a quotation |
| `get_neighbors(quotation_id)` | `GET /organizations/{id}/quotations/{quotationId}/neighbors` | Get a quotation's neighbors in the list |
| `edit(quotation_id)` | `POST /organizations/{id}/quotations/{quotationId}/edit` | Change a quotation's lines, customer or description |
| `get_editability(quotation_id)` | `GET /organizations/{id}/quotations/{quotationId}/editability` | Tell whether a quotation can still be changed |
| `share(quotation_id)` | `POST /organizations/{id}/quotations/{quotationId}/share` | Mark a quotation as handed to its customer |
| `approve(quotation_id)` | `POST /organizations/{id}/quotations/{quotationId}/approve` | Record that the customer accepted a quotation |
| `batch_share()` | `POST /organizations/{id}/quotations/batch-share` | Mark several quotations as handed to their customers |
| `batch_approve()` | `POST /organizations/{id}/quotations/batch-approve` | Record that customers accepted several quotations |
| `batch_order()` | `POST /organizations/{id}/quotations/batch-order` | Turn several accepted quotations into orders |
| `cancel(quotation_id)` | `POST /organizations/{id}/quotations/{quotationId}/cancel` | Cancel a quotation (refused or withdrawn) |
| `extend(quotation_id)` | `POST /organizations/{id}/quotations/{quotationId}/extend` | Extend a quotation's validity |
| `order(quotation_id)` | `POST /organizations/{id}/quotations/{quotationId}/order` | Turn an accepted quotation into an order |
| `invoice(quotation_id)` | `POST /organizations/{id}/quotations/{quotationId}/invoice` | Bill an accepted quotation |
| `send(quotation_id)` | `POST /organizations/{id}/quotations/{quotationId}/send` | Send a quotation by e-mail |

### `myle.organization("organization_…").quotations().status_history()`

| Method | HTTP | Summary |
|---|---|---|
| `list(quotation_id)` | `GET /organizations/{id}/quotations/{quotationId}/status-history` | List a quotation's status history |

### `myle.organization("organization_…").orders()`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/orders` | List the orders |
| `create()` | `POST /organizations/{id}/orders` | Create an order |
| `list_tags()` | `GET /organizations/{id}/orders/tags` | List the orders' tags |
| `get_eligibility()` | `GET /organizations/{id}/orders/eligibility` | Count what each batch would act on |
| `get(order_id)` | `GET /organizations/{id}/orders/{orderId}` | Get an order |
| `download_pdf(order_id)` | `GET /organizations/{id}/orders/{orderId}` | Get an order as a PDF file |
| `delete(order_id)` | `DELETE /organizations/{id}/orders/{orderId}` | Delete an order |
| `update(order_id)` | `PATCH /organizations/{id}/orders/{orderId}` | Change an order |
| `get_neighbors(order_id)` | `GET /organizations/{id}/orders/{orderId}/neighbors` | Get an order's neighbors in the list |
| `edit(order_id)` | `POST /organizations/{id}/orders/{orderId}/edit` | Change an order's lines, customer, delivery address or description |
| `get_editability(order_id)` | `GET /organizations/{id}/orders/{orderId}/editability` | Tell whether an order can still be changed |
| `share(order_id)` | `POST /organizations/{id}/orders/{orderId}/share` | Mark an order as handed to its customer |
| `approve(order_id)` | `POST /organizations/{id}/orders/{orderId}/approve` | Record that the customer confirmed an order |
| `mark_waiting_for_delivery(order_id)` | `POST /organizations/{id}/orders/{orderId}/mark-waiting-for-delivery` | Mark an order as prepared, waiting for its delivery |
| `cancel(order_id)` | `POST /organizations/{id}/orders/{orderId}/cancel` | Cancel an order |
| `batch_share()` | `POST /organizations/{id}/orders/batch-share` | Mark several orders as handed to their customers |
| `batch_approve()` | `POST /organizations/{id}/orders/batch-approve` | Record that customers confirmed several orders |
| `get_stock_availability(order_id)` | `GET /organizations/{id}/orders/{orderId}/stock-availability` | List the stocks an order's goods can leave from |
| `deliver(order_id)` | `POST /organizations/{id}/orders/{orderId}/deliver` | Deliver an order: make its delivery note |
| `invoice(order_id)` | `POST /organizations/{id}/orders/{orderId}/invoice` | Bill an order |
| `send(order_id)` | `POST /organizations/{id}/orders/{orderId}/send` | Send an order by e-mail |

### `myle.organization("organization_…").orders().status_history()`

| Method | HTTP | Summary |
|---|---|---|
| `list(order_id)` | `GET /organizations/{id}/orders/{orderId}/status-history` | List an order's status history |

### `myle.organization("organization_…").delivery_notes()`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/delivery-notes` | List the delivery notes |
| `create()` | `POST /organizations/{id}/delivery-notes` | Create a delivery note |
| `list_tags()` | `GET /organizations/{id}/delivery-notes/tags` | List the delivery notes' tags |
| `batch_invoice()` | `POST /organizations/{id}/delivery-notes/batch-invoice` | Bill several delivery notes: one invoice per customer |
| `get(delivery_note_id)` | `GET /organizations/{id}/delivery-notes/{deliveryNoteId}` | Get a delivery note |
| `download_pdf(delivery_note_id)` | `GET /organizations/{id}/delivery-notes/{deliveryNoteId}` | Get a delivery note as a PDF file |
| `delete(delivery_note_id)` | `DELETE /organizations/{id}/delivery-notes/{deliveryNoteId}` | Delete a delivery note |
| `update(delivery_note_id)` | `PATCH /organizations/{id}/delivery-notes/{deliveryNoteId}` | Change a delivery note |
| `get_neighbors(delivery_note_id)` | `GET /organizations/{id}/delivery-notes/{deliveryNoteId}/neighbors` | Get a delivery note's neighbors in the list |
| `edit(delivery_note_id)` | `POST /organizations/{id}/delivery-notes/{deliveryNoteId}/edit` | Change a delivery note's lines, customer, date or description |
| `get_editability(delivery_note_id)` | `GET /organizations/{id}/delivery-notes/{deliveryNoteId}/editability` | Tell whether a delivery note can still be changed |
| `invoice(delivery_note_id)` | `POST /organizations/{id}/delivery-notes/{deliveryNoteId}/invoice` | Bill a delivery note |
| `send(delivery_note_id)` | `POST /organizations/{id}/delivery-notes/{deliveryNoteId}/send` | Send a delivery note by e-mail |

### `myle.organization("organization_…").delivery_notes().status_history()`

| Method | HTTP | Summary |
|---|---|---|
| `list(delivery_note_id)` | `GET /organizations/{id}/delivery-notes/{deliveryNoteId}/status-history` | List a delivery note's status history |

### `myle.organization("organization_…").delivery_modes()`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/delivery-modes` | List the delivery modes |
| `get(delivery_mode_id)` | `GET /organizations/{id}/delivery-modes/{deliveryModeId}` | Get a delivery mode |

### `myle.organization("organization_…").expenses()`

| Method | HTTP | Summary |
|---|---|---|
| `list_paid_with_options()` | `GET /organizations/{id}/expenses/paid-with-options` | List the cards an expense can be paid with |
| `list()` | `GET /organizations/{id}/expenses` | List the expenses |
| `create()` | `POST /organizations/{id}/expenses` | Create an expense |
| `import()` | `POST /organizations/{id}/expenses/import` | Make expenses from a document |
| `list_supplier_suggestions()` | `GET /organizations/{id}/expenses/supplier-suggestions` | List the supplier suggestions of the expense form |
| `get(expense_id)` | `GET /organizations/{id}/expenses/{expenseId}` | Get an expense |
| `delete(expense_id)` | `DELETE /organizations/{id}/expenses/{expenseId}` | Delete an expense |
| `update(expense_id)` | `PATCH /organizations/{id}/expenses/{expenseId}` | Correct an expense |
| `get_neighbors(expense_id)` | `GET /organizations/{id}/expenses/{expenseId}/neighbors` | Get an expense's neighbors in the list |
| `submit(expense_id)` | `POST /organizations/{id}/expenses/{expenseId}/submit` | Submit an expense for review |
| `approve(expense_id)` | `POST /organizations/{id}/expenses/{expenseId}/approve` | Approve an expense: book it to the ledger |
| `refuse(expense_id)` | `POST /organizations/{id}/expenses/{expenseId}/refuse` | Refuse an expense |
| `reextract(expense_id)` | `POST /organizations/{id}/expenses/{expenseId}/reextract` | Read an expense's document again |
| `get_document(expense_id)` | `GET /organizations/{id}/expenses/{expenseId}/document` | Download an expense's document |
| `rotate_document(expense_id)` | `POST /organizations/{id}/expenses/{expenseId}/document/rotate` | Rotate the photo of a receipt |

### `myle.organization("organization_…").expenses().claimants()`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/expenses/claimants` | List the people who claim expenses |
| `get(user_id)` | `GET /organizations/{id}/expenses/claimants/{userId}` | Get a claimant |
| `update(user_id)` | `PATCH /organizations/{id}/expenses/claimants/{userId}` | Set a claimant up |
| `get_summary(user_id)` | `GET /organizations/{id}/expenses/claimants/{userId}/summary` | Download a person's monthly summary |

### `myle.organization("organization_…").expenses().reimbursements()`

| Method | HTTP | Summary |
|---|---|---|
| `preview()` | `POST /organizations/{id}/expenses/reimbursements/preview` | Preview a reimbursement |
| `list()` | `GET /organizations/{id}/expenses/reimbursements` | List the reimbursements |
| `create()` | `POST /organizations/{id}/expenses/reimbursements` | Reimburse expenses |
| `get(expense_reimbursement_id)` | `GET /organizations/{id}/expenses/reimbursements/{expenseReimbursementId}` | Get a reimbursement |
| `cancel(expense_reimbursement_id)` | `POST /organizations/{id}/expenses/reimbursements/{expenseReimbursementId}/cancel` | Cancel a reimbursement |

### `myle.organization("organization_…").mileage()`

| Method | HTTP | Summary |
|---|---|---|
| `get_summary()` | `GET /organizations/{id}/mileage/summary` | Get a person's year of allowances |
| `create_claim()` | `POST /organizations/{id}/mileage/claims` | Claim a month's allowance |
| `create_regularization()` | `POST /organizations/{id}/mileage/regularizations` | Regularize a year's allowances |

### `myle.organization("organization_…").mileage().vehicles()`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/mileage/vehicles` | List the vehicles |
| `create()` | `POST /organizations/{id}/mileage/vehicles` | Register a vehicle |
| `get(mileage_vehicle_id)` | `GET /organizations/{id}/mileage/vehicles/{mileageVehicleId}` | Get a vehicle |
| `update(mileage_vehicle_id)` | `PATCH /organizations/{id}/mileage/vehicles/{mileageVehicleId}` | Change a vehicle |

### `myle.organization("organization_…").mileage().trips()`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/mileage/trips` | List the trips |
| `create()` | `POST /organizations/{id}/mileage/trips` | Record a trip |
| `get(mileage_trip_id)` | `GET /organizations/{id}/mileage/trips/{mileageTripId}` | Get a trip |
| `delete(mileage_trip_id)` | `DELETE /organizations/{id}/mileage/trips/{mileageTripId}` | Delete a trip |
| `update(mileage_trip_id)` | `PATCH /organizations/{id}/mileage/trips/{mileageTripId}` | Correct a trip |

### `myle.organization("organization_…").inbound_mail()`

| Method | HTTP | Summary |
|---|---|---|
| `get()` | `GET /organizations/{id}/inbound-mail` | Get the deposit mailbox |
| `regenerate_address()` | `POST /organizations/{id}/inbound-mail/regenerate` | Make or replace the deposit address |
| `list_messages()` | `GET /organizations/{id}/inbound-mail/messages` | List the messages received |

### `myle.organization("organization_…").inbound_mail().senders()`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/inbound-mail/senders` | List the trusted senders |
| `create()` | `POST /organizations/{id}/inbound-mail/senders` | Trust a sender |
| `delete(inbound_mail_sender_id)` | `DELETE /organizations/{id}/inbound-mail/senders/{inboundMailSenderId}` | Forget a sender |

### `myle.organization("organization_…").journal_notes()`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/journal-notes` | List the journal's notes |
| `create()` | `POST /organizations/{id}/journal-notes` | File a note in the journal |
| `list_pinned()` | `GET /organizations/{id}/journal-notes/pinned` | List the pinned notes |
| `list_tags()` | `GET /organizations/{id}/journal-notes/tags` | List the journal's tags |
| `list_activity()` | `GET /organizations/{id}/journal-notes/activity` | Count the notes per day |
| `list_journal_read_receipts()` | `GET /organizations/{id}/journal-notes/read-receipts` | List who has read the journal |
| `mark_journal_read()` | `POST /organizations/{id}/journal-notes/mark-read` | Mark the journal read |
| `get(journal_note_id)` | `GET /organizations/{id}/journal-notes/{journalNoteId}` | Get a journal note |
| `delete(journal_note_id)` | `DELETE /organizations/{id}/journal-notes/{journalNoteId}` | Delete a journal note |
| `update(journal_note_id)` | `PATCH /organizations/{id}/journal-notes/{journalNoteId}` | Edit a journal note |
| `pin(journal_note_id)` | `POST /organizations/{id}/journal-notes/{journalNoteId}/pin` | Pin a journal note |
| `unpin(journal_note_id)` | `POST /organizations/{id}/journal-notes/{journalNoteId}/unpin` | Unpin a journal note |

### `myle.organization("organization_…").journal_notes().revisions()`

| Method | HTTP | Summary |
|---|---|---|
| `list(journal_note_id)` | `GET /organizations/{id}/journal-notes/{journalNoteId}/revisions` | List a journal note's prior versions |

### `myle.organization("organization_…").journal_notes().reactions()`

| Method | HTTP | Summary |
|---|---|---|
| `add(journal_note_id, reaction_id)` | `PUT /organizations/{id}/journal-notes/{journalNoteId}/reactions/{reactionId}` | React to a journal note |
| `remove(journal_note_id, reaction_id)` | `DELETE /organizations/{id}/journal-notes/{journalNoteId}/reactions/{reactionId}` | Take back a reaction to a journal note |

### `myle.organization("organization_…").einvoicing()`

| Method | HTTP | Summary |
|---|---|---|
| `get()` | `GET /organizations/{id}/einvoicing` | Get the organization's e-invoicing |
| `connect()` | `POST /organizations/{id}/einvoicing/connect` | Start connecting the organization to SuperPDP |
| `disconnect()` | `POST /organizations/{id}/einvoicing/disconnect` | Disconnect the organization from SuperPDP |
| `sync()` | `POST /organizations/{id}/einvoicing/sync` | Read the verification statuses from SuperPDP |
| `get_address()` | `GET /organizations/{id}/einvoicing/address` | Get the organization's electronic address |
| `replace_address()` | `PUT /organizations/{id}/einvoicing/address` | Choose the organization's electronic address |

### `myle.organization("organization_…").einvoices()`

| Method | HTTP | Summary |
|---|---|---|
| `list_outgoing_failures()` | `GET /organizations/{id}/einvoices/outgoing-failures` | List the failed submissions |

### `myle.organization("organization_…").incoming_einvoices()`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/incoming-einvoices` | List the incoming e-invoices |
| `get(incoming_einvoice_id)` | `GET /organizations/{id}/incoming-einvoices/{incomingEinvoiceId}` | Get an incoming e-invoice |
| `download_pdf(incoming_einvoice_id)` | `GET /organizations/{id}/incoming-einvoices/{incomingEinvoiceId}` | Get an incoming e-invoice as a PDF file |
| `download_xml(incoming_einvoice_id)` | `GET /organizations/{id}/incoming-einvoices/{incomingEinvoiceId}` | Get an incoming e-invoice as a XML file |
| `accept(incoming_einvoice_id)` | `POST /organizations/{id}/incoming-einvoices/{incomingEinvoiceId}/accept` | Accept an incoming e-invoice |
| `refuse(incoming_einvoice_id)` | `POST /organizations/{id}/incoming-einvoices/{incomingEinvoiceId}/refuse` | Refuse an incoming e-invoice |
| `dispute(incoming_einvoice_id)` | `POST /organizations/{id}/incoming-einvoices/{incomingEinvoiceId}/dispute` | Dispute an incoming e-invoice |
| `accept_partially(incoming_einvoice_id)` | `POST /organizations/{id}/incoming-einvoices/{incomingEinvoiceId}/accept-partially` | Accept an incoming e-invoice in part |
| `mark_paid(incoming_einvoice_id)` | `POST /organizations/{id}/incoming-einvoices/{incomingEinvoiceId}/mark-paid` | Mark an incoming e-invoice paid |

### `myle.organization("organization_…").payments_account()`

| Method | HTTP | Summary |
|---|---|---|
| `get()` | `GET /organizations/{id}/payments-account` | Get the organization's Stripe account |
| `start_onboarding()` | `POST /organizations/{id}/payments-account/onboarding` | Start or resume the Stripe onboarding |
| `create_dashboard_link()` | `POST /organizations/{id}/payments-account/dashboard-link` | Open the Stripe dashboard |
| `get_online_payment_setting()` | `GET /organizations/{id}/payments-account/online-payment` | Get the online payment of invoices |
| `replace_online_payment_setting()` | `PUT /organizations/{id}/payments-account/online-payment` | Turn the online payment of invoices on or off |
| `list_sepa_fees()` | `GET /organizations/{id}/payments-account/sepa-fees` | List the SEPA debits' fees |
| `get_sepa_quota()` | `GET /organizations/{id}/payments-account/sepa-quota` | Get the SEPA quota |

### `myle.organization("organization_…").chart_accounts()`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/chart-accounts` | List the chart of accounts |

### `myle.organization("organization_…").chart_account_mappings()`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/chart-account-mappings` | List the account mappings |

### `myle.organization("organization_…").journal_entries()`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/journal-entries` | List the journal entries |
| `get(journal_entry_id)` | `GET /organizations/{id}/journal-entries/{journalEntryId}` | Get a journal entry |

### `myle.organization("organization_…").journal_lines()`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/journal-lines` | List the journal lines |

### `myle.organization("organization_…").fiscal_years()`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/fiscal-years` | List the fiscal years |
| `get(fiscal_year_id)` | `GET /organizations/{id}/fiscal-years/{fiscalYearId}` | Get a fiscal year |

### `myle.organization("organization_…").reports()`

| Method | HTTP | Summary |
|---|---|---|
| `get_trial_balance()` | `GET /organizations/{id}/reports/trial-balance` | Get the trial balance |
| `get_general_ledger()` | `GET /organizations/{id}/reports/general-ledger` | Get the general ledger of an account |
| `get_financial_statements()` | `GET /organizations/{id}/reports/financial-statements` | Get the financial statements |
| `download_pdf()` | `GET /organizations/{id}/reports/financial-statements` | Get the financial statements as a PDF file |
| `get_vat_return()` | `GET /organizations/{id}/reports/vat-return` | Get the VAT return |
| `get_fec()` | `GET /organizations/{id}/reports/fec` | Get the FEC |
| `get_ledger_integrity()` | `GET /organizations/{id}/reports/ledger-integrity` | Check the ledger's integrity |
| `get_invoice_accounting_export()` | `GET /organizations/{id}/reports/invoice-accounting-export` | Export a period's invoices for an accounting software |

### `myle.organization("organization_…").vat_declarations()`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/vat-declarations` | List a year's VAT declarations |
| `get(vat_declaration_id)` | `GET /organizations/{id}/vat-declarations/{vatDeclarationId}` | Get a VAT declaration |
| `get_box_sources(vat_declaration_id)` | `GET /organizations/{id}/vat-declarations/{vatDeclarationId}/box-sources` | Get the lines behind a box of a VAT declaration |

### `myle.organization("organization_…").journal_attachments()`

| Method | HTTP | Summary |
|---|---|---|
| `upload()` | `POST /organizations/{id}/journal-attachments` | Upload a file to the logbook |
| `delete(journal_attachment_id)` | `DELETE /organizations/{id}/journal-attachments/{journalAttachmentId}` | Cancel an upload |
| `get_transcript(journal_attachment_id)` | `GET /organizations/{id}/journal-attachments/{journalAttachmentId}/transcript` | Read the transcript of a voice note |
| `request_transcript(journal_attachment_id)` | `POST /organizations/{id}/journal-attachments/{journalAttachmentId}/transcript` | Transcribe a voice note |
| `rotate(journal_attachment_id)` | `POST /organizations/{id}/journal-attachments/{journalAttachmentId}/rotate` | Rotate a photo of a note |

### `myle.organization("organization_…").chat_channels()`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/chat-channels` | List the organization's channels |
| `create()` | `POST /organizations/{id}/chat-channels` | Create a channel |

### `myle.organization("organization_…").chat_document_references()`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/chat-document-references` | Search the documents a message may refer to |

### `myle.organization("organization_…").presence()`

| Method | HTTP | Summary |
|---|---|---|
| `get_organization()` | `GET /organizations/{id}/presence` | Get who is there in an organization |
