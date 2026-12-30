# Myle

The official .NET SDK of the [Myle API](https://developers.myleapp.fr): typed resources (records), one
exception class per error code, auto-pagination with `IAsyncEnumerable<T>`, idempotent retries, `ETag` /
`If-Match`, `CancellationToken` everywhere. .NET 8, `HttpClient`, System.Text.Json source generation (trimming
and native AOT safe), no dependency. Generated from the API's OpenAPI document by `sdk/generator` (Apache-2.0).

SDK version `0.5.0`, built against `Myle-API-Version: 2026-11-21`.

```sh
dotnet add package Myle
```

## Quick start

### List, with pagination

```csharp
using Myle;

using var client = new MyleClient(); // reads MYLE_API_KEY; or new MyleClient("…")

var me = await client.Me.GetAsync();
var org = client.Organization("organization_…");

// await foreach follows nextCursor page after page
await foreach (var article in org.Articles.ListAsync(new ArticleListParams { Status = [ArticleStatus.Active] }))
    Console.WriteLine($"{article.Number} {article.Name}");
```

### Create

```csharp
var article = await org.Articles.CreateAsync(new ArticleCreateParams
{
    Number = "A0012",
    Name = "Foin de prairie",
    VatRate = "5.5",
    UnitPrice = new Money { Amount = "12.50", Currency = "EUR" },
});
Console.WriteLine($"{article.Id} {article.ETag}");
```

### Update with If-Match

```csharp
// A merge patch: a member never assigned is not sent; null clears it.
var updated = await org.Articles.UpdateAsync(article.Id,
    new ArticleUpdateParams { Name = "Foin de luzerne", AccountingNumber = null },
    new RequestOptions { IfMatch = article }); // 412 CorePreconditionFailedException if it changed since
```

### Handle errors

```csharp
try
{
    await org.Articles.CreateAsync(new ArticleCreateParams { Number = "A0012", Name = "Foin", VatRate = "5.5" });
}
catch (CoreConflictException e)
{
    Console.WriteLine($"number taken: {e.Context.Name}");
}
catch (MyleApiException e)
{
    Console.WriteLine($"{e.Status} {e.Code} {e.Message} {e.RequestId}");
}
```

### Download a file (invoice, PDF)

```csharp
var file = await org.Invoices.DownloadPdfAsync("invoice_…");
await file.SaveAsync(file.FileName ?? "invoice.pdf");
```

## The client

```csharp
var client = new MyleClient(new MyleClientOptions
{
    ApiKey = "…",                         // default: MYLE_API_KEY (an organization or a user key, opaque)
    ApiVersion = "2026-11-21",            // the Myle-API-Version sent; default: this SDK's
    BaseUrl = "https://api.myleapp.fr",   // default: MYLE_BASE_URL, else this
    MaxRetries = 2,                       // network errors, 429 and 5xx (when safe to repeat)
    Timeout = TimeSpan.FromSeconds(60),   // per attempt, body included; Timeout.InfiniteTimeSpan for none
    AcceptLanguage = "fr",                // the language of error messages; English by default
    OnDeprecation = notice => Log(notice), // once per operation served with an older behavior; null: silent
    HttpClient = httpClient,              // yours (IHttpClientFactory, a proxy); never disposed by the SDK
});
```

Resources follow the API's paths: `client.Organization(id).Articles` is `/organizations/{id}/articles`,
`client.Me` is `/me`. Every method takes the ids of its path first, then one parameters object
(`ArticleCreateParams`: the body's members and the query parameters, PascalCase), then `RequestOptions`
(`IfMatch`, `IdempotencyKey`, `Timeout`, `MaxRetries`, `Headers`, `AcceptLanguage`), then a
`CancellationToken`; overloads let you leave out what you do not need (`GetAsync(ct)`). Resources come back as
records with `ETag` and `LastResponse`; members this SDK does not know yet are kept in `ExtensionData`, and
enums are open (`ArticleStatus` wraps its string: an unknown value arrives as it is, `IsKnown` tells).

Merge patches (`UpdateAsync`) take `Optional<T>` members: never assigned, the member is not sent; assigned
`null`, it is sent as `null` and cleared; assigned a value, it is sent. Values convert implicitly
(`Name = "x"`, `Tags = new[] { "bio" }`); from a variable of an interface type, use `Optional.Of(list)`.

## Lists

A list method returns a `Paginator<T>` (an `IAsyncEnumerable<T>`): `await foreach` follows `nextCursor`.

```csharp
await foreach (var company in org.Companies.ListAsync(new CompanyListParams { Q = "gaec" }, ct))
    Console.WriteLine(company.Name);

var page = await org.Articles.ListAsync(new ArticleListParams { Limit = 200 }).FirstPageAsync(ct);
Console.WriteLine($"{page.Data.Count} {page.HasMore}");
var next = await page.NextPageAsync(ct);
var firstThousand = await org.Articles.ListAsync().ToListAsync(max: 1000, ct);
```

## Errors

Every error answer of the API is thrown as a `MyleApiException` subclass: the class of its error code, which
extends the class of its HTTP status (`ConflictException`, `NotFoundException`…). `Code` is stable, `Context`
is typed on a code's class (the raw `JsonElement` on `MyleApiException`), `Message` is the human sentence
(French or English: never parse it), `RequestId` is what support asks for, `RetryAfter` is set on 429. A
network failure is a `MyleConnectionException` (`MyleTimeoutException` for a timeout); a canceled token throws
`OperationCanceledException`, never retried. `MyleErrorCatalog.ExceptionTypes` maps every code to its class.

| Code | Status | Class |
|---|---|---|
| `core.bad-request` | 400 | `CoreBadRequestException` |
| `core.api-version-unsupported` | — | `CoreApiVersionUnsupportedException` |
| `core.module-required` | 402 | `CoreModuleRequiredException` |
| `core.subscription-required` | 402 | `CoreSubscriptionRequiredException` |
| `core.plan-limit-reached` | 402 | `CorePlanLimitReachedException` |
| `core.not-found` | 404 | `CoreNotFoundException` |
| `core.method-not-allowed` | 405 | `CoreMethodNotAllowedException` |
| `core.not-acceptable` | 406 | `CoreNotAcceptableException` |
| `core.conflict` | 409 | `CoreConflictException` |
| `core.precondition-failed` | 412 | `CorePreconditionFailedException` |
| `core.payload-too-large` | 413 | `CorePayloadTooLargeException` |
| `core.unsupported-media-type` | 415 | `CoreUnsupportedMediaTypeException` |
| `core.validation-failed` | 422 | `CoreValidationFailedException` |
| `core.idempotency-key-reused` | 422 | `CoreIdempotencyKeyReusedException` |
| `core.idempotency-key-in-use` | 409 | `CoreIdempotencyKeyInUseException` |
| `core.rate-limited` | 429 | `CoreRateLimitedException` |
| `core.internal-error` | 500 | `CoreInternalException` |
| `core.bad-gateway` | 502 | `CoreBadGatewayException` |
| `core.unavailable` | 503 | `CoreUnavailableException` |
| `auth.credential.missing` | 401 | `AuthCredentialMissingException` |
| `auth.credential.invalid` | 401 | `AuthCredentialInvalidException` |
| `auth.credential.expired` | 401 | `AuthCredentialExpiredException` |
| `auth.credential.revoked` | 401 | `AuthCredentialRevokedException` |
| `auth.right.missing` | 403 | `AuthRightMissingException` |
| `auth.email.unconfirmed` | 403 | `AuthEmailUnconfirmedException` |
| `auth.session.refused` | 403 | `AuthSessionRefusedException` |
| `auth.api-key.organization-not-allowed` | 403 | `AuthApiKeyOrganizationNotAllowedException` |
| `auth.session.required` | 403 | `AuthSessionRequiredException` |
| `auth.step-up.required` | 403 | `AuthStepUpRequiredException` |
| `auth.api-key.limit-reached` | 409 | `AuthApiKeyLimitReachedException` |
| `articles.barcode.duplicate` | 409 | `ArticleBarcodeDuplicateException` |
| `articles.barcode.outside-company-prefix` | 422 | `ArticleBarcodeOutsideCompanyPrefixException` |
| `crm.company.identifier-required` | 422 | `CrmCompanyIdentifierRequiredException` |
| `crm.company.invalid-identifier` | 422 | `CrmCompanyInvalidIdentifierException` |
| `crm.company.invalid-siret` | 422 | `CrmCompanyInvalidSiretException` |
| `crm.company.accounting-number-taken` | 409 | `CrmCompanyAccountingNumberTakenException` |
| `crm.postal-address.referenced` | 409 | `CrmPostalAddressReferencedException` |
| `billing.invoice.not-a-draft` | 409 | `BillingInvoiceNotADraftException` |
| `billing.invoice.stripe-imported` | 409 | `BillingInvoiceStripeImportedException` |
| `billing.invoice.foreign-article` | 422 | `BillingInvoiceForeignArticleException` |
| `billing.invoice.out-of-scope-reference` | 422 | `BillingInvoiceOutOfScopeReferenceException` |
| `billing.invoice.partial-credit-note` | 409 | `BillingInvoicePartialCreditNoteException` |
| `billing.invoice.facturx-unavailable` | 409 | `BillingInvoiceFacturxUnavailableException` |
| `billing.invoice.not-payable` | 409 | `BillingInvoiceNotPayableException` |
| `billing.invoice.already-paid` | 409 | `BillingInvoiceAlreadyPaidException` |
| `billing.invoice.credit-note-linked` | 409 | `BillingInvoiceCreditNoteLinkedException` |
| `billing.payment.not-removable` | 409 | `BillingPaymentNotRemovableException` |
| `billing.payment.stripe-collected` | 409 | `BillingPaymentStripeCollectedException` |
| `billing.invoice.not-creditable` | 409 | `BillingInvoiceNotCreditableException` |
| `billing.invoice.already-credited` | 409 | `BillingInvoiceAlreadyCreditedException` |
| `billing.invoice.deposit-deducted` | 409 | `BillingInvoiceDepositDeductedException` |
| `billing.invoice.einvoice-required` | 409 | `BillingInvoiceEinvoiceRequiredException` |
| `billing.invoice.recipient-unsubscribed` | — | `BillingInvoiceRecipientUnsubscribedException` |
| `billing.invoice.transition-refused` | 409 | `BillingInvoiceTransitionRefusedException` |
| `billing.invoice.generated-credit-note` | 409 | `BillingInvoiceGeneratedCreditNoteException` |
| `billing.invoice.not-editable` | 409 | `BillingInvoiceNotEditableException` |
| `billing.invoice.not-reinvoiceable` | 409 | `BillingInvoiceNotReinvoiceableException` |
| `billing.invoice.already-reinvoiced` | 409 | `BillingInvoiceAlreadyReinvoicedException` |
| `billing.invoice.not-a-credit-note` | 409 | `BillingInvoiceNotACreditNoteException` |
| `billing.invoice.correction-fixed` | 409 | `BillingInvoiceCorrectionFixedException` |
| `billing.invoice.not-correctable` | 409 | `BillingInvoiceNotCorrectableException` |
| `billing.invoice.not-duplicable` | — | `BillingInvoiceNotDuplicableException` |
| `billing.invoice.reinvoice-skipped` | — | `BillingInvoiceReinvoiceSkippedException` |
| `billing.invoice.reinvoice-conflict` | — | `BillingInvoiceReinvoiceConflictException` |
| `quotations.quotation.transition-refused` | 409 | `QuotationQuotationTransitionRefusedException` |
| `quotations.quotation.not-extendable` | 409 | `QuotationQuotationNotExtendableException` |
| `quotations.quotation.converted` | 409 | `QuotationQuotationConvertedException` |
| `quotations.quotation.already-invoiced` | 409 | `QuotationQuotationAlreadyInvoicedException` |
| `quotations.quotation.has-deposits` | 409 | `QuotationQuotationHasDepositsException` |
| `quotations.quotation.not-editable` | 409 | `QuotationQuotationNotEditableException` |
| `quotations.quotation.foreign-article` | 422 | `QuotationQuotationForeignArticleException` |
| `quotations.quotation.out-of-scope-reference` | 422 | `QuotationQuotationOutOfScopeReferenceException` |
| `quotations.quotation.recipient-unsubscribed` | — | `QuotationQuotationRecipientUnsubscribedException` |
| `orders.order.transition-refused` | 409 | `OrderOrderTransitionRefusedException` |
| `orders.order.not-deletable` | 409 | `OrderOrderNotDeletableException` |
| `orders.order.not-editable` | 409 | `OrderOrderNotEditableException` |
| `orders.order.foreign-article` | 422 | `OrderOrderForeignArticleException` |
| `orders.order.out-of-scope-reference` | 422 | `OrderOrderOutOfScopeReferenceException` |
| `orders.order.already-invoiced` | 409 | `OrderOrderAlreadyInvoicedException` |
| `orders.order.has-deposits` | 409 | `OrderOrderHasDepositsException` |
| `orders.order.shop-billed` | 409 | `OrderOrderShopBilledException` |
| `orders.order.recipient-unsubscribed` | — | `OrderOrderRecipientUnsubscribedException` |
| `delivery-notes.delivery-note.not-deletable` | 409 | `DeliveryNoteDeliveryNoteNotDeletableException` |
| `delivery-notes.delivery-note.not-editable` | 409 | `DeliveryNoteDeliveryNoteNotEditableException` |
| `delivery-notes.delivery-note.foreign-article` | 422 | `DeliveryNoteDeliveryNoteForeignArticleException` |
| `delivery-notes.delivery-note.out-of-scope-reference` | 422 | `DeliveryNoteDeliveryNoteOutOfScopeReferenceException` |
| `delivery-notes.delivery-note.already-invoiced` | 409 | `DeliveryNoteDeliveryNoteAlreadyInvoicedException` |
| `delivery-notes.delivery-note.billed-with-order` | 409 | `DeliveryNoteDeliveryNoteBilledWithOrderException` |
| `delivery-notes.delivery-note.deposit-draft-pending` | 409 | `DeliveryNoteDeliveryNoteDepositDraftPendingException` |
| `delivery-notes.delivery-note.recipient-unsubscribed` | — | `DeliveryNoteDeliveryNoteRecipientUnsubscribedException` |
| `delivery-notes.delivery-note.lot-blocked` | 409 | `DeliveryNoteDeliveryNoteLotBlockedException` |
| `expenses.expense.already-booked` | 409 | `ExpenseExpenseAlreadyBookedException` |
| `expenses.expense.refused` | 409 | `ExpenseExpenseRefusedException` |
| `expenses.expense.changed` | 409 | `ExpenseExpenseChangedException` |
| `expenses.expense.amount-mismatch` | 422 | `ExpenseExpenseAmountMismatchException` |
| `expenses.expense.missing-total` | 422 | `ExpenseExpenseMissingTotalException` |
| `expenses.expense.missing-euro-total` | 422 | `ExpenseExpenseMissingEuroTotalException` |
| `expenses.expense.reverse-charge-with-vat` | 422 | `ExpenseExpenseReverseChargeWithVatException` |
| `expenses.expense.vat-justification-missing` | 422 | `ExpenseExpenseVatJustificationMissingException` |
| `expenses.expense.duplicate-einvoice` | 409 | `ExpenseExpenseDuplicateEinvoiceException` |
| `expenses.expense.not-bookable` | 422 | `ExpenseExpenseNotBookableException` |
| `expenses.expense.reimbursed` | 409 | `ExpenseExpenseReimbursedException` |
| `expenses.expense.retained` | 409 | `ExpenseExpenseRetainedException` |
| `expenses.expense.duplicate` | 409 | `ExpenseExpenseDuplicateException` |
| `expenses.expense.type-not-allowed` | 415 | `ExpenseExpenseTypeNotAllowedException` |
| `expenses.expense.no-document` | 404 | `ExpenseExpenseNoDocumentException` |
| `expenses.expense.not-rotatable` | 415 | `ExpenseExpenseNotRotatableException` |
| `expenses.expense.image-too-large` | 413 | `ExpenseExpenseImageTooLargeException` |
| `expenses.expense.shared-demo-asset` | 409 | `ExpenseExpenseSharedDemoAssetException` |
| `expenses.reimbursement.plan-changed` | 409 | `ExpenseReimbursementPlanChangedException` |
| `expenses.reimbursement.claimant-account` | 422 | `ExpenseReimbursementClaimantAccountException` |
| `expenses.reimbursement.payer-account` | 422 | `ExpenseReimbursementPayerAccountException` |
| `expenses.reimbursement.bank-matched` | 409 | `ExpenseReimbursementBankMatchedException` |
| `expenses.mileage.trip-claimed` | 409 | `ExpenseMileageTripClaimedException` |
| `expenses.mileage.nothing-to-claim` | 409 | `ExpenseMileageNothingToClaimException` |
| `expenses.mileage.nothing-to-regularize` | 409 | `ExpenseMileageNothingToRegularizeException` |
| `expenses.mileage.changed` | 409 | `ExpenseMileageChangedException` |
| `expenses.inbound-mail.disabled` | 404 | `ExpenseInboundMailDisabledException` |
| `journal.journal-note.not-author` | 403 | `JournalJournalNoteNotAuthorException` |
| `journal.journal-note.empty` | 422 | `JournalJournalNoteEmptyException` |
| `journal.journal-note.source-deleted` | 409 | `JournalJournalNoteSourceDeletedException` |
| `journal.journal-note.source-ephemeral` | 409 | `JournalJournalNoteSourceEphemeralException` |
| `journal.journal-note.too-many-tags` | 422 | `JournalJournalNoteTooManyTagsException` |
| `journal.reaction.invalid-emoji` | 422 | `JournalReactionInvalidEmojiException` |
| `journal.attachment.type-not-allowed` | 415 | `JournalAttachmentTypeNotAllowedException` |
| `journal.attachment.file-too-large` | 413 | `JournalAttachmentFileTooLargeException` |
| `journal.attachment.storage-quota-exceeded` | 413 | `JournalAttachmentStorageQuotaExceededException` |
| `journal.attachment.demo-read-only` | 403 | `JournalAttachmentDemoReadOnlyException` |
| `journal.attachment.not-audio` | 422 | `JournalAttachmentNotAudioException` |
| `journal.attachment.expired` | 410 | `JournalAttachmentExpiredException` |
| `journal.attachment.no-transcript` | 404 | `JournalAttachmentNoTranscriptException` |
| `journal.attachment.not-note-author` | 403 | `JournalAttachmentNotNoteAuthorException` |
| `journal.attachment.not-rotatable` | 415 | `JournalAttachmentNotRotatableException` |
| `journal.attachment.image-too-large` | 413 | `JournalAttachmentImageTooLargeException` |
| `journal.attachment.shared-demo-asset` | 409 | `JournalAttachmentSharedDemoAssetException` |
| `journal.attachment.changed` | 409 | `JournalAttachmentChangedException` |
| `chat.channel.access-required` | 403 | `ChatChannelAccessRequiredException` |
| `chat.channel.join-required` | 403 | `ChatChannelJoinRequiredException` |
| `chat.channel.admin-required` | 403 | `ChatChannelAdminRequiredException` |
| `chat.channel.default-channel` | 409 | `ChatChannelDefaultChannelException` |
| `chat.channel.name-taken` | 409 | `ChatChannelNameTakenException` |
| `chat.channel.archived` | 409 | `ChatChannelArchivedException` |
| `chat.message.not-sender` | 403 | `ChatMessageNotSenderException` |
| `chat.message.system-message` | 409 | `ChatMessageSystemMessageException` |
| `chat.message.deleted` | 409 | `ChatMessageDeletedException` |
| `chat.message.edit-window-expired` | 409 | `ChatMessageEditWindowExpiredException` |
| `chat.message.empty` | 422 | `ChatMessageEmptyException` |
| `chat.message.consigned-in-journal` | 409 | `ChatMessageConsignedInJournalException` |
| `chat.message.own-message` | 422 | `ChatMessageOwnMessageException` |
| `chat.reaction.invalid-emoji` | 422 | `ChatReactionInvalidEmojiException` |
| `chat.block.self` | 422 | `ChatBlockSelfException` |
| `chat.attachment.type-not-allowed` | 415 | `ChatAttachmentTypeNotAllowedException` |
| `chat.attachment.file-too-large` | 413 | `ChatAttachmentFileTooLargeException` |
| `chat.attachment.storage-quota-exceeded` | 413 | `ChatAttachmentStorageQuotaExceededException` |
| `chat.attachment.demo-read-only` | 403 | `ChatAttachmentDemoReadOnlyException` |
| `chat.attachment.not-audio` | 422 | `ChatAttachmentNotAudioException` |
| `chat.attachment.expired` | 410 | `ChatAttachmentExpiredException` |
| `chat.attachment.no-transcript` | 404 | `ChatAttachmentNoTranscriptException` |
| `chat.attachment.not-sender` | 403 | `ChatAttachmentNotSenderException` |
| `chat.attachment.not-rotatable` | 415 | `ChatAttachmentNotRotatableException` |
| `chat.attachment.image-too-large` | 413 | `ChatAttachmentImageTooLargeException` |
| `chat.attachment.shared-demo-asset` | 409 | `ChatAttachmentSharedDemoAssetException` |
| `chat.attachment.changed` | 409 | `ChatAttachmentChangedException` |
| `accounting.ledger.tag-scoped` | 403 | `AccountingLedgerTagScopedException` |
| `accounting.ledger.incomplete` | 409 | `AccountingLedgerIncompleteException` |
| `accounting.report.period-spans-fiscal-years` | 422 | `AccountingReportPeriodSpansFiscalYearsException` |
| `accounting.report.too-large` | 422 | `AccountingReportTooLargeException` |
| `einvoicing.organization.paid-plan-required` | 402 | `EinvoicingOrganizationPaidPlanRequiredException` |
| `einvoicing.organization.not-subject` | 409 | `EinvoicingOrganizationNotSubjectException` |
| `einvoicing.connection.not-connected` | 409 | `EinvoicingConnectionNotConnectedException` |
| `einvoicing.routing-address.not-published` | 422 | `EinvoicingRoutingAddressNotPublishedException` |
| `einvoicing.einvoice.not-eligible` | 409 | `EinvoicingEinvoiceNotEligibleException` |
| `einvoicing.einvoice.not-retryable` | 409 | `EinvoicingEinvoiceNotRetryableException` |
| `einvoicing.einvoice.credit-note-reference-missing` | 409 | `EinvoicingEinvoiceCreditNoteReferenceMissingException` |
| `einvoicing.incoming-einvoice.already-settled` | 409 | `EinvoicingIncomingEinvoiceAlreadySettledException` |
| `einvoicing.incoming-einvoice.not-on-platform` | 409 | `EinvoicingIncomingEinvoiceNotOnPlatformException` |
| `einvoicing.incoming-einvoice.not-accepted` | 409 | `EinvoicingIncomingEinvoiceNotAcceptedException` |
| `payments.account.not-connected` | 409 | `PaymentAccountNotConnectedException` |
| `payments.account.demo` | 409 | `PaymentAccountDemoException` |
| `payments.account.suspended` | 409 | `PaymentAccountSuspendedException` |
| `payments.collection.disabled` | 409 | `PaymentCollectionDisabledException` |
| `payments.collection.paused` | 409 | `PaymentCollectionPausedException` |
| `payments.plan.collection-required` | 402 | `PaymentPlanCollectionRequiredException` |
| `payments.mandate.missing` | 409 | `PaymentMandateMissingException` |
| `payments.mandate.foreign-iban` | 409 | `PaymentMandateForeignIbanException` |
| `payments.mandate.invitations-throttled` | 429 | `PaymentMandateInvitationsThrottledException` |
| `payments.debit.not-debitable` | 409 | `PaymentDebitNotDebitableException` |
| `payments.debit.nothing-due` | 409 | `PaymentDebitNothingDueException` |
| `payments.debit.below-minimum` | 409 | `PaymentDebitBelowMinimumException` |
| `payments.debit.above-maximum` | 409 | `PaymentDebitAboveMaximumException` |
| `payments.debit.quota-reached` | 409 | `PaymentDebitQuotaReachedException` |
| `payments.refund.nothing-to-refund` | 409 | `PaymentRefundNothingToRefundException` |

## Files

An operation that answers a file (a PDF…) has a method of its own that returns a `FileDownload`: `Content`
(the bytes, as received, never decoded), `FileName` (from `Content-Disposition`: only its last path segment,
or null), `ContentType` and `LastResponse`; `SaveAsync(path)` writes the bytes. It is never parsed as the
JSON resource; its errors are thrown as for any call.

## Idempotency, retries, concurrency

- Operations that accept `Idempotency-Key` get one generated per call, reused by its retries: a create
  retried after a network error never creates twice. Set `RequestOptions.IdempotencyKey` to choose it (an
  order number makes a call safe to repeat across runs). `LastResponse.IdempotentReplayed` tells a replay.
- Retries (`MaxRetries`, 2 by default): network errors and 5xx when the call is safe to repeat (`GET`, `PUT`,
  `DELETE`, or a write with an idempotency key); 429 always, after `Retry-After` (seconds or an HTTP date;
  one above 60 s is not waited for); backoff with jitter otherwise.
- Every single resource comes with its `ETag`. Pass the resource, or its `ETag`, as `RequestOptions.IfMatch`
  to `UpdateAsync` / `DeleteAsync`: if someone changed it since, the call throws
  `CorePreconditionFailedException` (412) and changes nothing.

## Versioning

Each SDK release pins the contract date it was generated against (`MyleClient.DefaultApiVersion`,
`2026-11-21` here) and sends it as `Myle-API-Version`: an API change never changes what this code receives.
When the API answers an operation with an older behavior (`Deprecation`, `Sunset` headers), `OnDeprecation`
is called once per operation and client (a line on the standard error by default).

## Methods

### `client.Rights`

| Method | HTTP | Summary |
|---|---|---|
| `ListAsync()` | `GET /rights` | List the rights |

### `client.Articles`

| Method | HTTP | Summary |
|---|---|---|
| `SearchAsync(SearchArticleSearchParams)` | `GET /articles` | Search the articles across organizations |

### `client.Companies`

| Method | HTTP | Summary |
|---|---|---|
| `SearchAsync(SearchCompanySearchParams)` | `GET /companies` | Search the companies across organizations |

### `client.Invoices`

| Method | HTTP | Summary |
|---|---|---|
| `SearchAsync(SearchInvoiceSearchParams)` | `GET /invoices` | Search the invoices across organizations |

### `client.Quotations`

| Method | HTTP | Summary |
|---|---|---|
| `SearchAsync(SearchQuotationSearchParams)` | `GET /quotations` | Search the quotations across organizations |

### `client.Orders`

| Method | HTTP | Summary |
|---|---|---|
| `SearchAsync(SearchOrderSearchParams)` | `GET /orders` | Search the orders across organizations |

### `client.DeliveryNotes`

| Method | HTTP | Summary |
|---|---|---|
| `SearchAsync(SearchDeliveryNoteSearchParams)` | `GET /delivery-notes` | Search the delivery notes across organizations |

### `client.Me`

| Method | HTTP | Summary |
|---|---|---|
| `GetAsync()` | `GET /me` | Get the signed-in user |

### `client.Me.ApiKeys`

| Method | HTTP | Summary |
|---|---|---|
| `ListAsync()` | `GET /me/api-keys` | List my API keys |
| `CreateAsync(MyApiKeyCreateParams)` | `POST /me/api-keys` | Create a user key |
| `GetAsync(apiKeyId, MyApiKeyGetParams)` | `GET /me/api-keys/{apiKeyId}` | Get one of my API keys |
| `RevokeAsync(apiKeyId)` | `DELETE /me/api-keys/{apiKeyId}` | Revoke one of my API keys |
| `UpdateAsync(apiKeyId, MyApiKeyUpdateParams)` | `PATCH /me/api-keys/{apiKeyId}` | Change one of my API keys |
| `RotateAsync(apiKeyId)` | `POST /me/api-keys/{apiKeyId}/rotate` | Rotate one of my API keys |

### `client.Me.Journal`

| Method | HTTP | Summary |
|---|---|---|
| `GetUnreadSummaryAsync()` | `GET /me/journal/unread-summary` | Count what the caller has not read in the journals |

### `client.Me.Chat`

| Method | HTTP | Summary |
|---|---|---|
| `GetMeUnreadSummaryAsync()` | `GET /me/chat/unread-summary` | Count what the caller has not read in the discussions |
| `GetMeInboxAsync(MyChatGetMeInboxParams)` | `GET /me/chat/inbox` | Get what is waiting for the caller |

### `client.Me.Chat.BlockedUsers`

| Method | HTTP | Summary |
|---|---|---|
| `GetMeAsync()` | `GET /me/chat/blocked-users` | List the people the caller blocked |
| `BlockChatUserAsync(userId)` | `PUT /me/chat/blocked-users/{userId}` | Block a person |
| `UnblockChatUserAsync(userId)` | `DELETE /me/chat/blocked-users/{userId}` | Unblock a person |

### `client.Me.ChatMessages`

| Method | HTTP | Summary |
|---|---|---|
| `GetMeAsync(MyChatMessageGetMeParams)` | `GET /me/chat-messages` | Search the messages of all the caller's channels |

### `client.Me.ChatChannels`

| Method | HTTP | Summary |
|---|---|---|
| `GetMeAsync()` | `GET /me/chat-channels` | List the caller's channels |
| `GetMeChatChannelAsync(chatChannelId)` | `GET /me/chat-channels/{chatChannelId}` | Get a channel |
| `UpdateMeAsync(chatChannelId, MyChatChannelUpdateMeParams)` | `PATCH /me/chat-channels/{chatChannelId}` | Edit a channel |
| `ArchiveAsync(chatChannelId)` | `POST /me/chat-channels/{chatChannelId}/archive` | Archive a channel |
| `UnarchiveAsync(chatChannelId)` | `POST /me/chat-channels/{chatChannelId}/unarchive` | Restore an archived channel |
| `JoinAsync(chatChannelId)` | `POST /me/chat-channels/{chatChannelId}/join` | Join a public channel |
| `LeaveAsync(chatChannelId)` | `POST /me/chat-channels/{chatChannelId}/leave` | Leave a channel |
| `SetNotificationLevelAsync(chatChannelId, MyChatChannelSetNotificationLevelParams)` | `PUT /me/chat-channels/{chatChannelId}/notification-level` | Set the notification level of a channel |
| `MarkReadAsync(chatChannelId, MyChatChannelMarkReadParams)` | `POST /me/chat-channels/{chatChannelId}/mark-read` | Mark a channel read |
| `SignalChatTypingAsync(chatChannelId)` | `POST /me/chat-channels/{chatChannelId}/typing` | Say the caller is typing in a channel |

### `client.Me.ChatChannels.Members`

| Method | HTTP | Summary |
|---|---|---|
| `AddAsync(chatChannelId, userId)` | `PUT /me/chat-channels/{chatChannelId}/members/{userId}` | Add a member to a channel |
| `RemoveAsync(chatChannelId, userId)` | `DELETE /me/chat-channels/{chatChannelId}/members/{userId}` | Remove a member from a channel |

### `client.Me.ChatChannels.ReadReceipts`

| Method | HTTP | Summary |
|---|---|---|
| `ListAsync(chatChannelId)` | `GET /me/chat-channels/{chatChannelId}/read-receipts` | List who has read a channel |

### `client.Me.ChatChannels.Activity`

| Method | HTTP | Summary |
|---|---|---|
| `ListAsync(chatChannelId, MyChatChannelActivityListParams)` | `GET /me/chat-channels/{chatChannelId}/activity` | Count the messages per day |

### `client.Me.ChatChannels.Messages`

| Method | HTTP | Summary |
|---|---|---|
| `ListChatAsync(chatChannelId, MyChatChannelMessageListChatParams)` | `GET /me/chat-channels/{chatChannelId}/messages` | List a channel's messages |
| `CreateChatAsync(chatChannelId, MyChatChannelMessageCreateChatParams)` | `POST /me/chat-channels/{chatChannelId}/messages` | Write a message |
| `GetChatAsync(chatChannelId, chatMessageId)` | `GET /me/chat-channels/{chatChannelId}/messages/{chatMessageId}` | Get a message |
| `DeleteChatAsync(chatChannelId, chatMessageId)` | `DELETE /me/chat-channels/{chatChannelId}/messages/{chatMessageId}` | Delete a message |
| `UpdateChatAsync(chatChannelId, chatMessageId, MyChatChannelMessageUpdateChatParams)` | `PATCH /me/chat-channels/{chatChannelId}/messages/{chatMessageId}` | Edit a message |
| `ReportChatAsync(chatChannelId, chatMessageId, MyChatChannelMessageReportChatParams)` | `POST /me/chat-channels/{chatChannelId}/messages/{chatMessageId}/report` | Report a message |
| `GetChatLinkPreviewAsync(chatChannelId, chatMessageId, MyChatChannelMessageGetChatLinkPreviewParams)` | `GET /me/chat-channels/{chatChannelId}/messages/{chatMessageId}/link-preview` | Get the card of a link in a message |
| `GetChatThreadAsync(chatChannelId, chatMessageId)` | `GET /me/chat-channels/{chatChannelId}/messages/{chatMessageId}/thread` | Get a thread |
| `FollowChatThreadAsync(chatChannelId, chatMessageId)` | `POST /me/chat-channels/{chatChannelId}/messages/{chatMessageId}/follow-thread` | Follow a thread |
| `UnfollowChatThreadAsync(chatChannelId, chatMessageId)` | `POST /me/chat-channels/{chatChannelId}/messages/{chatMessageId}/unfollow-thread` | Stop following a thread |
| `MarkChatThreadReadAsync(chatChannelId, chatMessageId, MyChatChannelMessageMarkChatThreadReadParams)` | `POST /me/chat-channels/{chatChannelId}/messages/{chatMessageId}/mark-thread-read` | Mark a thread read |

### `client.Me.ChatChannels.Messages.Reactions`

| Method | HTTP | Summary |
|---|---|---|
| `AddChatMessageAsync(chatChannelId, chatMessageId, reactionId)` | `PUT /me/chat-channels/{chatChannelId}/messages/{chatMessageId}/reactions/{reactionId}` | React to a message |
| `RemoveChatMessageAsync(chatChannelId, chatMessageId, reactionId)` | `DELETE /me/chat-channels/{chatChannelId}/messages/{chatMessageId}/reactions/{reactionId}` | Take back a reaction to a message |

### `client.Me.ChatChannels.Attachments`

| Method | HTTP | Summary |
|---|---|---|
| `UploadChatAsync(chatChannelId, MyChatChannelAttachmentUploadChatParams)` | `POST /me/chat-channels/{chatChannelId}/attachments` | Upload a file to a channel |
| `DeleteChatAsync(chatChannelId, chatAttachmentId)` | `DELETE /me/chat-channels/{chatChannelId}/attachments/{chatAttachmentId}` | Cancel an upload |
| `GetChatTranscriptAsync(chatChannelId, chatAttachmentId)` | `GET /me/chat-channels/{chatChannelId}/attachments/{chatAttachmentId}/transcript` | Read the transcript of a voice note |
| `RequestChatTranscriptAsync(chatChannelId, chatAttachmentId)` | `POST /me/chat-channels/{chatChannelId}/attachments/{chatAttachmentId}/transcript` | Transcribe a voice note |
| `RotateChatAsync(chatChannelId, chatAttachmentId, MyChatChannelAttachmentRotateChatParams)` | `POST /me/chat-channels/{chatChannelId}/attachments/{chatAttachmentId}/rotate` | Rotate a photo of a message |

### `client.Me.Presence`

| Method | HTTP | Summary |
|---|---|---|
| `SetMeAsync(MyPresenceSetMeParams)` | `PUT /me/presence` | Declare a device's presence |
| `GetMeSettingsAsync()` | `GET /me/presence/settings` | Get the caller's presence settings |
| `UpdateMeSettingsAsync(MyPresenceUpdateMeSettingsParams)` | `PATCH /me/presence/settings` | Change the caller's presence settings |

### `client.Organization("organization_…")`

| Method | HTTP | Summary |
|---|---|---|
| `GetAsync()` | `GET /organizations/{id}` | Get an organization |

### `client.Organization("organization_…").ApiKeys`

| Method | HTTP | Summary |
|---|---|---|
| `ListAsync()` | `GET /organizations/{id}/api-keys` | List the organization's API keys |
| `CreateAsync(ApiKeyCreateParams)` | `POST /organizations/{id}/api-keys` | Create an organization key |
| `GetAsync(apiKeyId)` | `GET /organizations/{id}/api-keys/{apiKeyId}` | Get one of the organization's API keys |
| `RevokeAsync(apiKeyId)` | `DELETE /organizations/{id}/api-keys/{apiKeyId}` | Revoke one of the organization's API keys |
| `UpdateAsync(apiKeyId, ApiKeyUpdateParams)` | `PATCH /organizations/{id}/api-keys/{apiKeyId}` | Change one of the organization's API keys |
| `RotateAsync(apiKeyId)` | `POST /organizations/{id}/api-keys/{apiKeyId}/rotate` | Rotate one of the organization's API keys |

### `client.Organization("organization_…").Articles`

| Method | HTTP | Summary |
|---|---|---|
| `ListAsync(ArticleListParams)` | `GET /organizations/{id}/articles` | List the articles |
| `CreateAsync(ArticleCreateParams)` | `POST /organizations/{id}/articles` | Create an article |
| `ListTagsAsync()` | `GET /organizations/{id}/articles/tags` | List the articles' tags |
| `GetAsync(articleId)` | `GET /organizations/{id}/articles/{articleId}` | Get an article |
| `DeleteAsync(articleId)` | `DELETE /organizations/{id}/articles/{articleId}` | Delete an article |
| `UpdateAsync(articleId, ArticleUpdateParams)` | `PATCH /organizations/{id}/articles/{articleId}` | Change an article |
| `GetNeighborsAsync(articleId, ArticleGetNeighborsParams)` | `GET /organizations/{id}/articles/{articleId}/neighbors` | Get an article's neighbors in the list |

### `client.Organization("organization_…").Articles.Barcodes`

| Method | HTTP | Summary |
|---|---|---|
| `CreateAsync(articleId, ArticleBarcodeCreateParams)` | `POST /organizations/{id}/articles/{articleId}/barcodes` | Add a barcode to an article |
| `GetAsync(articleId, barcodeId)` | `GET /organizations/{id}/articles/{articleId}/barcodes/{barcodeId}` | Get a barcode of an article |
| `DeleteAsync(articleId, barcodeId)` | `DELETE /organizations/{id}/articles/{articleId}/barcodes/{barcodeId}` | Remove a barcode from an article |
| `UpdateAsync(articleId, barcodeId, ArticleBarcodeUpdateParams)` | `PATCH /organizations/{id}/articles/{articleId}/barcodes/{barcodeId}` | Change a barcode of an article |

### `client.Organization("organization_…").Companies`

| Method | HTTP | Summary |
|---|---|---|
| `ListTagsAsync()` | `GET /organizations/{id}/companies/tags` | List the companies' tags |
| `GetNeighborsAsync(companyId, CompanyGetNeighborsParams)` | `GET /organizations/{id}/companies/{companyId}/neighbors` | Get a company's neighbors in a list |
| `ListAsync(CompanyListParams)` | `GET /organizations/{id}/companies` | List the companies |
| `CreateAsync(CompanyCreateParams)` | `POST /organizations/{id}/companies` | Create a company |
| `GetAsync(companyId)` | `GET /organizations/{id}/companies/{companyId}` | Get a company |
| `DeleteAsync(companyId)` | `DELETE /organizations/{id}/companies/{companyId}` | Delete a company |
| `UpdateAsync(companyId, CompanyUpdateParams)` | `PATCH /organizations/{id}/companies/{companyId}` | Change a company |
| `GetEinvoicingRoutingAsync(companyId)` | `GET /organizations/{id}/companies/{companyId}/einvoicing-routing` | Get a customer's e-invoicing routing |
| `ReplaceEinvoicingRoutingAsync(companyId, CompanyReplaceEinvoicingRoutingParams)` | `PUT /organizations/{id}/companies/{companyId}/einvoicing-routing` | Choose a customer's electronic address |
| `GetSepaMandateAsync(companyId)` | `GET /organizations/{id}/companies/{companyId}/sepa-mandate` | Get a customer's SEPA mandate |

### `client.Organization("organization_…").Companies.EmailAddresses`

| Method | HTTP | Summary |
|---|---|---|
| `CreateAsync(companyId, CompanyEmailAddressCreateParams)` | `POST /organizations/{id}/companies/{companyId}/email-addresses` | Add an e-mail address to a company |
| `DeleteAsync(companyId, companyEmailAddressId)` | `DELETE /organizations/{id}/companies/{companyId}/email-addresses/{companyEmailAddressId}` | Remove an e-mail address from a company |
| `UpdateAsync(companyId, companyEmailAddressId, CompanyEmailAddressUpdateParams)` | `PATCH /organizations/{id}/companies/{companyId}/email-addresses/{companyEmailAddressId}` | Change an e-mail address of a company |
| `ResubscribeAsync(companyId, companyEmailAddressId)` | `POST /organizations/{id}/companies/{companyId}/email-addresses/{companyEmailAddressId}/resubscribe` | Subscribe an e-mail address of a company again |

### `client.Organization("organization_…").Companies.PostalAddresses`

| Method | HTTP | Summary |
|---|---|---|
| `CreateAsync(companyId, CompanyPostalAddressCreateParams)` | `POST /organizations/{id}/companies/{companyId}/postal-addresses` | Add a postal address to a company |
| `GetAsync(companyId, postalAddressId)` | `GET /organizations/{id}/companies/{companyId}/postal-addresses/{postalAddressId}` | Get a postal address of a company |
| `DeleteAsync(companyId, postalAddressId)` | `DELETE /organizations/{id}/companies/{companyId}/postal-addresses/{postalAddressId}` | Remove a postal address from a company |
| `UpdateAsync(companyId, postalAddressId, CompanyPostalAddressUpdateParams)` | `PATCH /organizations/{id}/companies/{companyId}/postal-addresses/{postalAddressId}` | Change a postal address of a company |

### `client.Organization("organization_…").Companies.SepaMandate`

| Method | HTTP | Summary |
|---|---|---|
| `CreateInvitationAsync(companyId, CompanySepaMandateCreateInvitationParams)` | `POST /organizations/{id}/companies/{companyId}/sepa-mandate/invitation` | Invite a customer to sign a SEPA mandate |
| `RevokeAsync(companyId)` | `POST /organizations/{id}/companies/{companyId}/sepa-mandate/revoke` | Revoke a customer's SEPA mandate |

### `client.Organization("organization_…").Invoices`

| Method | HTTP | Summary |
|---|---|---|
| `ListAsync(InvoiceListParams)` | `GET /organizations/{id}/invoices` | List the invoices |
| `CreateAsync(InvoiceCreateParams)` | `POST /organizations/{id}/invoices` | Create a draft invoice |
| `ListTagsAsync()` | `GET /organizations/{id}/invoices/tags` | List the invoices' tags |
| `GetEligibilityAsync(InvoiceGetEligibilityParams)` | `GET /organizations/{id}/invoices/eligibility` | Count what each batch would act on |
| `GetAsync(invoiceId)` | `GET /organizations/{id}/invoices/{invoiceId}` | Get an invoice |
| `DownloadPdfAsync(invoiceId, GetInvoicePdfParams)` | `GET /organizations/{id}/invoices/{invoiceId}` (`Accept: application/pdf`) | Get an invoice as a PDF file |
| `DeleteAsync(invoiceId)` | `DELETE /organizations/{id}/invoices/{invoiceId}` | Delete a draft invoice |
| `UpdateAsync(invoiceId, InvoiceUpdateParams)` | `PATCH /organizations/{id}/invoices/{invoiceId}` | Change a draft invoice |
| `GetNeighborsAsync(invoiceId, InvoiceGetNeighborsParams)` | `GET /organizations/{id}/invoices/{invoiceId}/neighbors` | Get an invoice's neighbors in the list |
| `ValidateAsync(invoiceId)` | `POST /organizations/{id}/invoices/{invoiceId}/validate` | Validate an invoice |
| `BatchValidateAsync(InvoiceBatchValidateParams)` | `POST /organizations/{id}/invoices/batch-validate` | Validate several invoices |
| `BatchShareAsync(InvoiceBatchShareParams)` | `POST /organizations/{id}/invoices/batch-share` | Mark several invoices as handed to their customers |
| `BatchCreatePaymentsAsync(InvoiceBatchCreatePaymentsParams)` | `POST /organizations/{id}/invoices/batch-payments` | Record payments on several invoices |
| `BatchCreateCreditNotesAsync(InvoiceBatchCreateCreditNotesParams)` | `POST /organizations/{id}/invoices/batch-credit-notes` | Cancel several invoices with credit notes |
| `BatchDuplicateAsync(InvoiceBatchDuplicateParams)` | `POST /organizations/{id}/invoices/batch-duplicate` | Duplicate several invoices as drafts |
| `SendAsync(invoiceId, InvoiceSendParams)` | `POST /organizations/{id}/invoices/{invoiceId}/send` | Send an invoice by e-mail |
| `EditAsync(invoiceId, InvoiceEditParams)` | `POST /organizations/{id}/invoices/{invoiceId}/edit` | Change a draft's lines, customer or description |
| `GetEditabilityAsync(invoiceId)` | `GET /organizations/{id}/invoices/{invoiceId}/editability` | Tell whether a draft can still be changed |
| `ShareAsync(invoiceId, InvoiceShareParams)` | `POST /organizations/{id}/invoices/{invoiceId}/share` | Mark an invoice as handed to its customer |
| `MarkLostAsync(invoiceId)` | `POST /organizations/{id}/invoices/{invoiceId}/mark-lost` | Write an invoice off as lost |
| `UnpayAsync(invoiceId)` | `POST /organizations/{id}/invoices/{invoiceId}/unpay` | Take an invoice back to unpaid |
| `ReinvoiceAsync(invoiceId)` | `POST /organizations/{id}/invoices/{invoiceId}/reinvoice` | Re-bill a credit note as a new draft |
| `SetCorrectedInvoiceAsync(invoiceId, InvoiceSetCorrectedInvoiceParams)` | `POST /organizations/{id}/invoices/{invoiceId}/set-corrected-invoice` | Name the invoice a credit note corrects |
| `GetEinvoiceAsync(invoiceId)` | `GET /organizations/{id}/invoices/{invoiceId}/einvoice` | Get an invoice's e-invoice |
| `SubmitEinvoiceAsync(invoiceId)` | `POST /organizations/{id}/invoices/{invoiceId}/submit-einvoice` | Submit an invoice through the e-invoicing network |
| `DebitAsync(invoiceId)` | `POST /organizations/{id}/invoices/{invoiceId}/debit` | Debit an invoice by SEPA |
| `RefundAsync(invoiceId)` | `POST /organizations/{id}/invoices/{invoiceId}/refund` | Refund an invoice's Stripe payments |
| `GetPaymentStatusAsync(invoiceId)` | `GET /organizations/{id}/invoices/{invoiceId}/payment-status` | Get an invoice's payment status |

### `client.Organization("organization_…").Invoices.CreditNotes`

| Method | HTTP | Summary |
|---|---|---|
| `CreateAsync(invoiceId)` | `POST /organizations/{id}/invoices/{invoiceId}/credit-notes` | Cancel an invoice with a credit note |

### `client.Organization("organization_…").Invoices.CorrectableInvoices`

| Method | HTTP | Summary |
|---|---|---|
| `ListAsync(invoiceId, InvoiceCorrectableInvoiceListParams)` | `GET /organizations/{id}/invoices/{invoiceId}/correctable-invoices` | List the invoices a credit note can correct |

### `client.Organization("organization_…").Invoices.StatusHistory`

| Method | HTTP | Summary |
|---|---|---|
| `ListAsync(invoiceId)` | `GET /organizations/{id}/invoices/{invoiceId}/status-history` | List an invoice's status history |

### `client.Organization("organization_…").Invoices.Payments`

| Method | HTTP | Summary |
|---|---|---|
| `ListAsync(invoiceId)` | `GET /organizations/{id}/invoices/{invoiceId}/payments` | List an invoice's payments |
| `CreateAsync(invoiceId, InvoicePaymentCreateParams)` | `POST /organizations/{id}/invoices/{invoiceId}/payments` | Record a payment on an invoice |
| `GetAsync(invoiceId, paymentId)` | `GET /organizations/{id}/invoices/{invoiceId}/payments/{paymentId}` | Get a payment of an invoice |
| `DeleteAsync(invoiceId, paymentId)` | `DELETE /organizations/{id}/invoices/{invoiceId}/payments/{paymentId}` | Remove a payment of an invoice |

### `client.Organization("organization_…").Quotations`

| Method | HTTP | Summary |
|---|---|---|
| `ListAsync(QuotationListParams)` | `GET /organizations/{id}/quotations` | List the quotations |
| `CreateAsync(QuotationCreateParams)` | `POST /organizations/{id}/quotations` | Create a quotation |
| `ListTagsAsync()` | `GET /organizations/{id}/quotations/tags` | List the quotations' tags |
| `GetEligibilityAsync(QuotationGetEligibilityParams)` | `GET /organizations/{id}/quotations/eligibility` | Count what each batch would act on |
| `GetAsync(quotationId)` | `GET /organizations/{id}/quotations/{quotationId}` | Get a quotation |
| `DownloadPdfAsync(quotationId)` | `GET /organizations/{id}/quotations/{quotationId}` (`Accept: application/pdf`) | Get a quotation as a PDF file |
| `DeleteAsync(quotationId)` | `DELETE /organizations/{id}/quotations/{quotationId}` | Delete a quotation |
| `UpdateAsync(quotationId, QuotationUpdateParams)` | `PATCH /organizations/{id}/quotations/{quotationId}` | Change a quotation |
| `GetNeighborsAsync(quotationId, QuotationGetNeighborsParams)` | `GET /organizations/{id}/quotations/{quotationId}/neighbors` | Get a quotation's neighbors in the list |
| `EditAsync(quotationId, QuotationEditParams)` | `POST /organizations/{id}/quotations/{quotationId}/edit` | Change a quotation's lines, customer or description |
| `GetEditabilityAsync(quotationId)` | `GET /organizations/{id}/quotations/{quotationId}/editability` | Tell whether a quotation can still be changed |
| `ShareAsync(quotationId)` | `POST /organizations/{id}/quotations/{quotationId}/share` | Mark a quotation as handed to its customer |
| `ApproveAsync(quotationId)` | `POST /organizations/{id}/quotations/{quotationId}/approve` | Record that the customer accepted a quotation |
| `BatchShareAsync(QuotationBatchShareParams)` | `POST /organizations/{id}/quotations/batch-share` | Mark several quotations as handed to their customers |
| `BatchApproveAsync(QuotationBatchApproveParams)` | `POST /organizations/{id}/quotations/batch-approve` | Record that customers accepted several quotations |
| `BatchOrderAsync(QuotationBatchOrderParams)` | `POST /organizations/{id}/quotations/batch-order` | Turn several accepted quotations into orders |
| `CancelAsync(quotationId)` | `POST /organizations/{id}/quotations/{quotationId}/cancel` | Cancel a quotation (refused or withdrawn) |
| `ExtendAsync(quotationId, QuotationExtendParams)` | `POST /organizations/{id}/quotations/{quotationId}/extend` | Extend a quotation's validity |
| `OrderAsync(quotationId)` | `POST /organizations/{id}/quotations/{quotationId}/order` | Turn an accepted quotation into an order |
| `InvoiceAsync(quotationId)` | `POST /organizations/{id}/quotations/{quotationId}/invoice` | Bill an accepted quotation |
| `SendAsync(quotationId, QuotationSendParams)` | `POST /organizations/{id}/quotations/{quotationId}/send` | Send a quotation by e-mail |

### `client.Organization("organization_…").Quotations.StatusHistory`

| Method | HTTP | Summary |
|---|---|---|
| `ListAsync(quotationId)` | `GET /organizations/{id}/quotations/{quotationId}/status-history` | List a quotation's status history |

### `client.Organization("organization_…").Orders`

| Method | HTTP | Summary |
|---|---|---|
| `ListAsync(OrderListParams)` | `GET /organizations/{id}/orders` | List the orders |
| `CreateAsync(OrderCreateParams)` | `POST /organizations/{id}/orders` | Create an order |
| `ListTagsAsync()` | `GET /organizations/{id}/orders/tags` | List the orders' tags |
| `GetEligibilityAsync(OrderGetEligibilityParams)` | `GET /organizations/{id}/orders/eligibility` | Count what each batch would act on |
| `GetAsync(orderId)` | `GET /organizations/{id}/orders/{orderId}` | Get an order |
| `DownloadPdfAsync(orderId)` | `GET /organizations/{id}/orders/{orderId}` (`Accept: application/pdf`) | Get an order as a PDF file |
| `DeleteAsync(orderId)` | `DELETE /organizations/{id}/orders/{orderId}` | Delete an order |
| `UpdateAsync(orderId, OrderUpdateParams)` | `PATCH /organizations/{id}/orders/{orderId}` | Change an order |
| `GetNeighborsAsync(orderId, OrderGetNeighborsParams)` | `GET /organizations/{id}/orders/{orderId}/neighbors` | Get an order's neighbors in the list |
| `EditAsync(orderId, OrderEditParams)` | `POST /organizations/{id}/orders/{orderId}/edit` | Change an order's lines, customer, delivery address or description |
| `GetEditabilityAsync(orderId)` | `GET /organizations/{id}/orders/{orderId}/editability` | Tell whether an order can still be changed |
| `ShareAsync(orderId)` | `POST /organizations/{id}/orders/{orderId}/share` | Mark an order as handed to its customer |
| `ApproveAsync(orderId)` | `POST /organizations/{id}/orders/{orderId}/approve` | Record that the customer confirmed an order |
| `MarkWaitingForDeliveryAsync(orderId)` | `POST /organizations/{id}/orders/{orderId}/mark-waiting-for-delivery` | Mark an order as prepared, waiting for its delivery |
| `CancelAsync(orderId)` | `POST /organizations/{id}/orders/{orderId}/cancel` | Cancel an order |
| `BatchShareAsync(OrderBatchShareParams)` | `POST /organizations/{id}/orders/batch-share` | Mark several orders as handed to their customers |
| `BatchApproveAsync(OrderBatchApproveParams)` | `POST /organizations/{id}/orders/batch-approve` | Record that customers confirmed several orders |
| `GetStockAvailabilityAsync(orderId)` | `GET /organizations/{id}/orders/{orderId}/stock-availability` | List the stocks an order's goods can leave from |
| `DeliverAsync(orderId, OrderDeliverParams)` | `POST /organizations/{id}/orders/{orderId}/deliver` | Deliver an order: make its delivery note |
| `InvoiceAsync(orderId, OrderInvoiceParams)` | `POST /organizations/{id}/orders/{orderId}/invoice` | Bill an order |
| `SendAsync(orderId, OrderSendParams)` | `POST /organizations/{id}/orders/{orderId}/send` | Send an order by e-mail |

### `client.Organization("organization_…").Orders.StatusHistory`

| Method | HTTP | Summary |
|---|---|---|
| `ListAsync(orderId)` | `GET /organizations/{id}/orders/{orderId}/status-history` | List an order's status history |

### `client.Organization("organization_…").DeliveryNotes`

| Method | HTTP | Summary |
|---|---|---|
| `ListAsync(DeliveryNoteListParams)` | `GET /organizations/{id}/delivery-notes` | List the delivery notes |
| `CreateAsync(DeliveryNoteCreateParams)` | `POST /organizations/{id}/delivery-notes` | Create a delivery note |
| `ListTagsAsync()` | `GET /organizations/{id}/delivery-notes/tags` | List the delivery notes' tags |
| `BatchInvoiceAsync(DeliveryNoteBatchInvoiceParams)` | `POST /organizations/{id}/delivery-notes/batch-invoice` | Bill several delivery notes: one invoice per customer |
| `GetAsync(deliveryNoteId)` | `GET /organizations/{id}/delivery-notes/{deliveryNoteId}` | Get a delivery note |
| `DownloadPdfAsync(deliveryNoteId)` | `GET /organizations/{id}/delivery-notes/{deliveryNoteId}` (`Accept: application/pdf`) | Get a delivery note as a PDF file |
| `DeleteAsync(deliveryNoteId)` | `DELETE /organizations/{id}/delivery-notes/{deliveryNoteId}` | Delete a delivery note |
| `UpdateAsync(deliveryNoteId, DeliveryNoteUpdateParams)` | `PATCH /organizations/{id}/delivery-notes/{deliveryNoteId}` | Change a delivery note |
| `GetNeighborsAsync(deliveryNoteId, DeliveryNoteGetNeighborsParams)` | `GET /organizations/{id}/delivery-notes/{deliveryNoteId}/neighbors` | Get a delivery note's neighbors in the list |
| `EditAsync(deliveryNoteId, DeliveryNoteEditParams)` | `POST /organizations/{id}/delivery-notes/{deliveryNoteId}/edit` | Change a delivery note's lines, customer, date or description |
| `GetEditabilityAsync(deliveryNoteId)` | `GET /organizations/{id}/delivery-notes/{deliveryNoteId}/editability` | Tell whether a delivery note can still be changed |
| `InvoiceAsync(deliveryNoteId)` | `POST /organizations/{id}/delivery-notes/{deliveryNoteId}/invoice` | Bill a delivery note |
| `SendAsync(deliveryNoteId, DeliveryNoteSendParams)` | `POST /organizations/{id}/delivery-notes/{deliveryNoteId}/send` | Send a delivery note by e-mail |

### `client.Organization("organization_…").DeliveryNotes.StatusHistory`

| Method | HTTP | Summary |
|---|---|---|
| `ListAsync(deliveryNoteId)` | `GET /organizations/{id}/delivery-notes/{deliveryNoteId}/status-history` | List a delivery note's status history |

### `client.Organization("organization_…").DeliveryModes`

| Method | HTTP | Summary |
|---|---|---|
| `ListAsync(DeliveryModeListParams)` | `GET /organizations/{id}/delivery-modes` | List the delivery modes |
| `GetAsync(deliveryModeId)` | `GET /organizations/{id}/delivery-modes/{deliveryModeId}` | Get a delivery mode |

### `client.Organization("organization_…").Expenses`

| Method | HTTP | Summary |
|---|---|---|
| `ListPaidWithOptionsAsync()` | `GET /organizations/{id}/expenses/paid-with-options` | List the cards an expense can be paid with |
| `ListAsync(ExpenseListParams)` | `GET /organizations/{id}/expenses` | List the expenses |
| `CreateAsync(ExpenseCreateParams)` | `POST /organizations/{id}/expenses` | Create an expense |
| `ImportAsync(ExpenseImportParams)` | `POST /organizations/{id}/expenses/import` | Make expenses from a document |
| `ListSupplierSuggestionsAsync(ExpenseListSupplierSuggestionsParams)` | `GET /organizations/{id}/expenses/supplier-suggestions` | List the supplier suggestions of the expense form |
| `GetAsync(expenseId)` | `GET /organizations/{id}/expenses/{expenseId}` | Get an expense |
| `DeleteAsync(expenseId)` | `DELETE /organizations/{id}/expenses/{expenseId}` | Delete an expense |
| `UpdateAsync(expenseId, ExpenseUpdateParams)` | `PATCH /organizations/{id}/expenses/{expenseId}` | Correct an expense |
| `GetNeighborsAsync(expenseId, ExpenseGetNeighborsParams)` | `GET /organizations/{id}/expenses/{expenseId}/neighbors` | Get an expense's neighbors in the list |
| `SubmitAsync(expenseId)` | `POST /organizations/{id}/expenses/{expenseId}/submit` | Submit an expense for review |
| `ApproveAsync(expenseId, ExpenseApproveParams)` | `POST /organizations/{id}/expenses/{expenseId}/approve` | Approve an expense: book it to the ledger |
| `RefuseAsync(expenseId, ExpenseRefuseParams)` | `POST /organizations/{id}/expenses/{expenseId}/refuse` | Refuse an expense |
| `ReextractAsync(expenseId)` | `POST /organizations/{id}/expenses/{expenseId}/reextract` | Read an expense's document again |
| `GetDocumentAsync(expenseId, GetExpenseDocumentParams)` | `GET /organizations/{id}/expenses/{expenseId}/document` (`Accept: application/octet-stream`) | Download an expense's document |
| `RotateDocumentAsync(expenseId, ExpenseRotateDocumentParams)` | `POST /organizations/{id}/expenses/{expenseId}/document/rotate` | Rotate the photo of a receipt |

### `client.Organization("organization_…").Expenses.Claimants`

| Method | HTTP | Summary |
|---|---|---|
| `ListAsync()` | `GET /organizations/{id}/expenses/claimants` | List the people who claim expenses |
| `GetAsync(userId)` | `GET /organizations/{id}/expenses/claimants/{userId}` | Get a claimant |
| `UpdateAsync(userId, ExpenseClaimantUpdateParams)` | `PATCH /organizations/{id}/expenses/claimants/{userId}` | Set a claimant up |
| `GetSummaryAsync(userId, GetExpenseClaimantSummaryParams)` | `GET /organizations/{id}/expenses/claimants/{userId}/summary` (`Accept: application/pdf`) | Download a person's monthly summary |

### `client.Organization("organization_…").Expenses.Reimbursements`

| Method | HTTP | Summary |
|---|---|---|
| `PreviewAsync(ExpenseReimbursementPreviewParams)` | `POST /organizations/{id}/expenses/reimbursements/preview` | Preview a reimbursement |
| `ListAsync(ExpenseReimbursementListParams)` | `GET /organizations/{id}/expenses/reimbursements` | List the reimbursements |
| `CreateAsync(ExpenseReimbursementCreateParams)` | `POST /organizations/{id}/expenses/reimbursements` | Reimburse expenses |
| `GetAsync(expenseReimbursementId)` | `GET /organizations/{id}/expenses/reimbursements/{expenseReimbursementId}` | Get a reimbursement |
| `CancelAsync(expenseReimbursementId)` | `POST /organizations/{id}/expenses/reimbursements/{expenseReimbursementId}/cancel` | Cancel a reimbursement |

### `client.Organization("organization_…").Mileage`

| Method | HTTP | Summary |
|---|---|---|
| `GetSummaryAsync(MileageGetSummaryParams)` | `GET /organizations/{id}/mileage/summary` | Get a person's year of allowances |
| `CreateClaimAsync(MileageCreateClaimParams)` | `POST /organizations/{id}/mileage/claims` | Claim a month's allowance |
| `CreateRegularizationAsync(MileageCreateRegularizationParams)` | `POST /organizations/{id}/mileage/regularizations` | Regularize a year's allowances |

### `client.Organization("organization_…").Mileage.Vehicles`

| Method | HTTP | Summary |
|---|---|---|
| `ListAsync(MileageVehicleListParams)` | `GET /organizations/{id}/mileage/vehicles` | List the vehicles |
| `CreateAsync(MileageVehicleCreateParams)` | `POST /organizations/{id}/mileage/vehicles` | Register a vehicle |
| `GetAsync(mileageVehicleId)` | `GET /organizations/{id}/mileage/vehicles/{mileageVehicleId}` | Get a vehicle |
| `UpdateAsync(mileageVehicleId, MileageVehicleUpdateParams)` | `PATCH /organizations/{id}/mileage/vehicles/{mileageVehicleId}` | Change a vehicle |

### `client.Organization("organization_…").Mileage.Trips`

| Method | HTTP | Summary |
|---|---|---|
| `ListAsync(MileageTripListParams)` | `GET /organizations/{id}/mileage/trips` | List the trips |
| `CreateAsync(MileageTripCreateParams)` | `POST /organizations/{id}/mileage/trips` | Record a trip |
| `GetAsync(mileageTripId)` | `GET /organizations/{id}/mileage/trips/{mileageTripId}` | Get a trip |
| `DeleteAsync(mileageTripId)` | `DELETE /organizations/{id}/mileage/trips/{mileageTripId}` | Delete a trip |
| `UpdateAsync(mileageTripId, MileageTripUpdateParams)` | `PATCH /organizations/{id}/mileage/trips/{mileageTripId}` | Correct a trip |

### `client.Organization("organization_…").InboundMail`

| Method | HTTP | Summary |
|---|---|---|
| `GetAsync()` | `GET /organizations/{id}/inbound-mail` | Get the deposit mailbox |
| `RegenerateAddressAsync()` | `POST /organizations/{id}/inbound-mail/regenerate` | Make or replace the deposit address |
| `ListMessagesAsync(InboundMailListMessagesParams)` | `GET /organizations/{id}/inbound-mail/messages` | List the messages received |

### `client.Organization("organization_…").InboundMail.Senders`

| Method | HTTP | Summary |
|---|---|---|
| `ListAsync()` | `GET /organizations/{id}/inbound-mail/senders` | List the trusted senders |
| `CreateAsync(InboundMailSenderCreateParams)` | `POST /organizations/{id}/inbound-mail/senders` | Trust a sender |
| `DeleteAsync(inboundMailSenderId)` | `DELETE /organizations/{id}/inbound-mail/senders/{inboundMailSenderId}` | Forget a sender |

### `client.Organization("organization_…").JournalNotes`

| Method | HTTP | Summary |
|---|---|---|
| `ListAsync(JournalNoteListParams)` | `GET /organizations/{id}/journal-notes` | List the journal's notes |
| `CreateAsync(JournalNoteCreateParams)` | `POST /organizations/{id}/journal-notes` | File a note in the journal |
| `ListPinnedAsync()` | `GET /organizations/{id}/journal-notes/pinned` | List the pinned notes |
| `ListTagsAsync()` | `GET /organizations/{id}/journal-notes/tags` | List the journal's tags |
| `ListActivityAsync(JournalNoteListActivityParams)` | `GET /organizations/{id}/journal-notes/activity` | Count the notes per day |
| `ListJournalReadReceiptsAsync()` | `GET /organizations/{id}/journal-notes/read-receipts` | List who has read the journal |
| `MarkJournalReadAsync(JournalNoteMarkJournalReadParams)` | `POST /organizations/{id}/journal-notes/mark-read` | Mark the journal read |
| `GetAsync(journalNoteId)` | `GET /organizations/{id}/journal-notes/{journalNoteId}` | Get a journal note |
| `DeleteAsync(journalNoteId)` | `DELETE /organizations/{id}/journal-notes/{journalNoteId}` | Delete a journal note |
| `UpdateAsync(journalNoteId, JournalNoteUpdateParams)` | `PATCH /organizations/{id}/journal-notes/{journalNoteId}` | Edit a journal note |
| `PinAsync(journalNoteId)` | `POST /organizations/{id}/journal-notes/{journalNoteId}/pin` | Pin a journal note |
| `UnpinAsync(journalNoteId)` | `POST /organizations/{id}/journal-notes/{journalNoteId}/unpin` | Unpin a journal note |

### `client.Organization("organization_…").JournalNotes.Revisions`

| Method | HTTP | Summary |
|---|---|---|
| `ListAsync(journalNoteId)` | `GET /organizations/{id}/journal-notes/{journalNoteId}/revisions` | List a journal note's prior versions |

### `client.Organization("organization_…").JournalNotes.Reactions`

| Method | HTTP | Summary |
|---|---|---|
| `AddAsync(journalNoteId, reactionId)` | `PUT /organizations/{id}/journal-notes/{journalNoteId}/reactions/{reactionId}` | React to a journal note |
| `RemoveAsync(journalNoteId, reactionId)` | `DELETE /organizations/{id}/journal-notes/{journalNoteId}/reactions/{reactionId}` | Take back a reaction to a journal note |

### `client.Organization("organization_…").Einvoicing`

| Method | HTTP | Summary |
|---|---|---|
| `GetAsync()` | `GET /organizations/{id}/einvoicing` | Get the organization's e-invoicing |
| `ConnectAsync()` | `POST /organizations/{id}/einvoicing/connect` | Start connecting the organization to SuperPDP |
| `DisconnectAsync()` | `POST /organizations/{id}/einvoicing/disconnect` | Disconnect the organization from SuperPDP |
| `SyncAsync()` | `POST /organizations/{id}/einvoicing/sync` | Read the verification statuses from SuperPDP |
| `GetAddressAsync()` | `GET /organizations/{id}/einvoicing/address` | Get the organization's electronic address |
| `ReplaceAddressAsync(EinvoicingResourceReplaceAddressParams)` | `PUT /organizations/{id}/einvoicing/address` | Choose the organization's electronic address |

### `client.Organization("organization_…").Einvoices`

| Method | HTTP | Summary |
|---|---|---|
| `ListOutgoingFailuresAsync()` | `GET /organizations/{id}/einvoices/outgoing-failures` | List the failed submissions |

### `client.Organization("organization_…").IncomingEinvoices`

| Method | HTTP | Summary |
|---|---|---|
| `ListAsync(IncomingEinvoiceListParams)` | `GET /organizations/{id}/incoming-einvoices` | List the incoming e-invoices |
| `GetAsync(incomingEinvoiceId)` | `GET /organizations/{id}/incoming-einvoices/{incomingEinvoiceId}` | Get an incoming e-invoice |
| `DownloadPdfAsync(incomingEinvoiceId)` | `GET /organizations/{id}/incoming-einvoices/{incomingEinvoiceId}` (`Accept: application/pdf`) | Get an incoming e-invoice as a PDF file |
| `DownloadXmlAsync(incomingEinvoiceId)` | `GET /organizations/{id}/incoming-einvoices/{incomingEinvoiceId}` (`Accept: application/xml`) | Get an incoming e-invoice as a XML file |
| `AcceptAsync(incomingEinvoiceId)` | `POST /organizations/{id}/incoming-einvoices/{incomingEinvoiceId}/accept` | Accept an incoming e-invoice |
| `RefuseAsync(incomingEinvoiceId, IncomingEinvoiceRefuseParams)` | `POST /organizations/{id}/incoming-einvoices/{incomingEinvoiceId}/refuse` | Refuse an incoming e-invoice |
| `DisputeAsync(incomingEinvoiceId, IncomingEinvoiceDisputeParams)` | `POST /organizations/{id}/incoming-einvoices/{incomingEinvoiceId}/dispute` | Dispute an incoming e-invoice |
| `AcceptPartiallyAsync(incomingEinvoiceId, IncomingEinvoiceAcceptPartiallyParams)` | `POST /organizations/{id}/incoming-einvoices/{incomingEinvoiceId}/accept-partially` | Accept an incoming e-invoice in part |
| `MarkPaidAsync(incomingEinvoiceId, IncomingEinvoiceMarkPaidParams)` | `POST /organizations/{id}/incoming-einvoices/{incomingEinvoiceId}/mark-paid` | Mark an incoming e-invoice paid |

### `client.Organization("organization_…").PaymentsAccount`

| Method | HTTP | Summary |
|---|---|---|
| `GetAsync()` | `GET /organizations/{id}/payments-account` | Get the organization's Stripe account |
| `StartOnboardingAsync(PaymentsAccountResourceStartOnboardingParams)` | `POST /organizations/{id}/payments-account/onboarding` | Start or resume the Stripe onboarding |
| `CreateDashboardLinkAsync()` | `POST /organizations/{id}/payments-account/dashboard-link` | Open the Stripe dashboard |
| `GetOnlinePaymentSettingAsync()` | `GET /organizations/{id}/payments-account/online-payment` | Get the online payment of invoices |
| `ReplaceOnlinePaymentSettingAsync(PaymentsAccountResourceReplaceOnlinePaymentSettingParams)` | `PUT /organizations/{id}/payments-account/online-payment` | Turn the online payment of invoices on or off |
| `ListSepaFeesAsync(PaymentsAccountResourceListSepaFeesParams)` | `GET /organizations/{id}/payments-account/sepa-fees` | List the SEPA debits' fees |
| `GetSepaQuotaAsync()` | `GET /organizations/{id}/payments-account/sepa-quota` | Get the SEPA quota |

### `client.Organization("organization_…").ChartAccounts`

| Method | HTTP | Summary |
|---|---|---|
| `ListAsync()` | `GET /organizations/{id}/chart-accounts` | List the chart of accounts |

### `client.Organization("organization_…").ChartAccountMappings`

| Method | HTTP | Summary |
|---|---|---|
| `ListAsync()` | `GET /organizations/{id}/chart-account-mappings` | List the account mappings |

### `client.Organization("organization_…").JournalEntries`

| Method | HTTP | Summary |
|---|---|---|
| `ListAsync(JournalEntryListParams)` | `GET /organizations/{id}/journal-entries` | List the journal entries |
| `GetAsync(journalEntryId)` | `GET /organizations/{id}/journal-entries/{journalEntryId}` | Get a journal entry |

### `client.Organization("organization_…").JournalLines`

| Method | HTTP | Summary |
|---|---|---|
| `ListAsync(JournalLineListParams)` | `GET /organizations/{id}/journal-lines` | List the journal lines |

### `client.Organization("organization_…").FiscalYears`

| Method | HTTP | Summary |
|---|---|---|
| `ListAsync()` | `GET /organizations/{id}/fiscal-years` | List the fiscal years |
| `GetAsync(fiscalYearId)` | `GET /organizations/{id}/fiscal-years/{fiscalYearId}` | Get a fiscal year |

### `client.Organization("organization_…").Reports`

| Method | HTTP | Summary |
|---|---|---|
| `GetTrialBalanceAsync(ReportGetTrialBalanceParams)` | `GET /organizations/{id}/reports/trial-balance` | Get the trial balance |
| `GetGeneralLedgerAsync(ReportGetGeneralLedgerParams)` | `GET /organizations/{id}/reports/general-ledger` | Get the general ledger of an account |
| `GetFinancialStatementsAsync(ReportGetFinancialStatementsParams)` | `GET /organizations/{id}/reports/financial-statements` | Get the financial statements |
| `DownloadPdfAsync(GetFinancialStatementsPdfParams)` | `GET /organizations/{id}/reports/financial-statements` (`Accept: application/pdf`) | Get the financial statements as a PDF file |
| `GetVatReturnAsync(ReportGetVatReturnParams)` | `GET /organizations/{id}/reports/vat-return` | Get the VAT return |
| `GetFecAsync(GetFecParams)` | `GET /organizations/{id}/reports/fec` (`Accept: text/plain`) | Get the FEC |
| `GetLedgerIntegrityAsync()` | `GET /organizations/{id}/reports/ledger-integrity` | Check the ledger's integrity |
| `GetInvoiceAccountingExportAsync(GetInvoiceAccountingExportParams)` | `GET /organizations/{id}/reports/invoice-accounting-export` (`Accept: text/plain`) | Export a period's invoices for an accounting software |

### `client.Organization("organization_…").VatDeclarations`

| Method | HTTP | Summary |
|---|---|---|
| `ListAsync(VatDeclarationListParams)` | `GET /organizations/{id}/vat-declarations` | List a year's VAT declarations |
| `GetAsync(vatDeclarationId)` | `GET /organizations/{id}/vat-declarations/{vatDeclarationId}` | Get a VAT declaration |
| `GetBoxSourcesAsync(vatDeclarationId, VatDeclarationGetBoxSourcesParams)` | `GET /organizations/{id}/vat-declarations/{vatDeclarationId}/box-sources` | Get the lines behind a box of a VAT declaration |

### `client.Organization("organization_…").JournalAttachments`

| Method | HTTP | Summary |
|---|---|---|
| `UploadAsync(JournalAttachmentUploadParams)` | `POST /organizations/{id}/journal-attachments` | Upload a file to the logbook |
| `DeleteAsync(journalAttachmentId)` | `DELETE /organizations/{id}/journal-attachments/{journalAttachmentId}` | Cancel an upload |
| `GetTranscriptAsync(journalAttachmentId)` | `GET /organizations/{id}/journal-attachments/{journalAttachmentId}/transcript` | Read the transcript of a voice note |
| `RequestTranscriptAsync(journalAttachmentId)` | `POST /organizations/{id}/journal-attachments/{journalAttachmentId}/transcript` | Transcribe a voice note |
| `RotateAsync(journalAttachmentId, JournalAttachmentRotateParams)` | `POST /organizations/{id}/journal-attachments/{journalAttachmentId}/rotate` | Rotate a photo of a note |

### `client.Organization("organization_…").ChatChannels`

| Method | HTTP | Summary |
|---|---|---|
| `ListAsync(ChatChannelListParams)` | `GET /organizations/{id}/chat-channels` | List the organization's channels |
| `CreateAsync(ChatChannelCreateParams)` | `POST /organizations/{id}/chat-channels` | Create a channel |

### `client.Organization("organization_…").ChatDocumentReferences`

| Method | HTTP | Summary |
|---|---|---|
| `ListAsync(ChatDocumentReferenceListParams)` | `GET /organizations/{id}/chat-document-references` | Search the documents a message may refer to |

### `client.Organization("organization_…").Presence`

| Method | HTTP | Summary |
|---|---|---|
| `GetOrganizationAsync()` | `GET /organizations/{id}/presence` | Get who is there in an organization |
