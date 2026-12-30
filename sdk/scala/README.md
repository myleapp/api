# myle-scala

The official Scala SDK of the [Myle API](https://developers.myleapp.fr): a synchronous client and a `Future`
one on [sttp client 4](https://sttp.softwaremill.com), case classes with circe codecs, one exception class per
error code in a sealed tree, auto-pagination, idempotent retries, `ETag` / `If-Match`. Scala 3 and 2.13, JDK ≥ 17.
Generated from the API's OpenAPI document by `sdk/generator` (Apache-2.0).

SDK version `0.5.0`, built against `Myle-API-Version: 2026-11-21`.

```scala
libraryDependencies += "fr.myleapp" %% "myle-scala" % "0.5.0"
```

## Quick start

```scala
import fr.myleapp.myle._
import fr.myleapp.myle.models._

val client = MyleClient() // reads MYLE_API_KEY; or MyleClient("…")

val me = client.me.get()
val org = client.organization("organization_…")
```

### List, page after page

```scala
for (article <- org.articles.list(ListArticlesParams(status = List(ArticleStatus.Active))))
  println(s"${article.number} ${article.name}")
```

### Create

```scala
val article = org.articles.create(CreateArticle(number = "A0012", name = "Foin de prairie", vatRate = "5.5"))
println(article.etag) // its version, for IfMatch
```

### Update with `If-Match`

```scala
val updated = org.articles.update(
  article.id,
  UpdateArticle(name = Patch("Foin de luzerne"), accountingNumber = Patch.Null), // Null clears, Absent leaves
  ifMatch = IfMatch(article) // or IfMatch(etag): 412 CorePreconditionFailedError if it changed since
)
```

### Handle errors

```scala
try org.articles.create(CreateArticle(number = "A0012", name = "Foin", vatRate = "5.5"))
catch {
  case e: CoreConflictError => println(s"number taken: ${e.context.name}")
  case e: MyleApiError      => println(s"${e.status} ${e.code} ${e.message} ${e.requestId}")
}
```

### Files

An operation that answers a file (a PDF…) has a method of its own that returns a `FileDownload`: `data`
(an `Array[Byte]`, as received, never decoded), `filename` (from `Content-Disposition`, last path segment
only, or `None`), `contentType` and `lastResponse`; `save(path)` writes the bytes. Errors are thrown as for
any call.

```scala
val pdf = org.invoices.downloadPdf("invoice_…", GetInvoicePdfParams(format = Some(InvoiceFormat.Facturx)))
pdf.save(java.nio.file.Paths.get(pdf.filename.getOrElse("invoice.pdf")))
```

## The client

```scala
MyleClient(MyleConfig(
  apiKey = Some("…"),            // default: MYLE_API_KEY (an organization or a user key, opaque)
  apiVersion = "2026-11-21",     // the Myle-API-Version sent; default: this SDK's
  baseUrl = Some("https://api.myleapp.fr"), // default: MYLE_BASE_URL, else this
  maxRetries = 2,                // network errors, 429 and 5xx (when safe to repeat)
  timeout = 60.seconds,          // per attempt (Duration.Inf: none)
  acceptLanguage = Some("fr"),   // the language of error messages; English by default
  onDeprecation = Some(n => log(n.message)) // once per operation served with an older behavior; None: silent
))
```

Resources follow the API's paths: `client.organization(id).articles` is `/organizations/{id}/articles`,
`client.me` is `/me`. A method takes the ids of its path first, then one parameters case class (the body,
`CreateArticle`, or the query, `ListArticlesParams`; camelCase members as on the wire), then
`idempotencyKey` or `ifMatch` where the operation takes them, then `options = RequestOptions(timeout, maxRetries,
headers, acceptLanguage)`. An optional member is an `Option` (left out when `None`); in a merge patch
(`Update…`) it is a `Patch`: `Patch.Absent` (the default) is not sent, `Patch.Null` clears, `Patch(v)` sets.
Resources come back as case classes; `raw` gives the JSON as received, `etag` and `lastResponse` the response.
Enums are open: `ArticleStatus("NEW")` is kept when the API adds a value (`isKnown` is false).

### The `Future` client

```scala
import scala.concurrent.ExecutionContext.Implicits.global

val client = MyleClient.future() // MyleClient.future(apiKey), MyleClient.future(config, backend)
client.organization("organization_…").companies.list(ListCompaniesParams(q = Some("gaec")))
  .foreach(company => println(company.name)) // Future[Unit], one page after the other
```

The same resources and methods, answering `Future`s; an error fails the `Future` with the exception the sync
client throws. Both run on sttp's default backends (the JDK `HttpClient`); pass your own sttp backend
(`MyleClient(config, Some(backend))`) for proxies, logging or another engine. `close()` releases the default one.

## Lists

```scala
for (company <- org.companies.list(ListCompaniesParams(q = Some("gaec")))) println(company.name) // follows nextCursor

val page = org.articles.list(ListArticlesParams(limit = Some(200))).firstPage()
page.data; page.hasMore; page.nextPage() // Option[Page[Article]]
val first1000 = org.articles.list().toList(max = 1000)
val lazily = org.articles.list().lazyList // also .iterator, .pages
```

With the `Future` client: `firstPage()` and `page.nextPage()` answer `Future`s, `toList(max)` and `foreach`
walk the pages.

## Errors

Every error answer of the API is thrown as a `MyleApiError` subclass: the class of its error code, which
extends the class of its HTTP status (`ConflictError`, `NotFoundError`…). `code` is stable, `context` is
typed by the code's class, `message` is the human sentence (French or English: never parse it), `requestId`
is what support asks for. A network failure is a `MyleConnectionError` (`MyleTimeoutError` for a timeout).
The tree is sealed. An unknown code falls back on its status class.

| Code | Status | Class |
|---|---|---|
| `core.bad-request` | 400 | `CoreBadRequestError` |
| `core.api-version-unsupported` | — | `CoreApiVersionUnsupportedError` |
| `core.module-required` | 402 | `CoreModuleRequiredError` |
| `core.subscription-required` | 402 | `CoreSubscriptionRequiredError` |
| `core.plan-limit-reached` | 402 | `CorePlanLimitReachedError` |
| `core.not-found` | 404 | `CoreNotFoundError` |
| `core.method-not-allowed` | 405 | `CoreMethodNotAllowedError` |
| `core.not-acceptable` | 406 | `CoreNotAcceptableError` |
| `core.conflict` | 409 | `CoreConflictError` |
| `core.precondition-failed` | 412 | `CorePreconditionFailedError` |
| `core.payload-too-large` | 413 | `CorePayloadTooLargeError` |
| `core.unsupported-media-type` | 415 | `CoreUnsupportedMediaTypeError` |
| `core.validation-failed` | 422 | `CoreValidationFailedError` |
| `core.idempotency-key-reused` | 422 | `CoreIdempotencyKeyReusedError` |
| `core.idempotency-key-in-use` | 409 | `CoreIdempotencyKeyInUseError` |
| `core.rate-limited` | 429 | `CoreRateLimitedError` |
| `core.internal-error` | 500 | `CoreInternalError` |
| `core.bad-gateway` | 502 | `CoreBadGatewayError` |
| `core.unavailable` | 503 | `CoreUnavailableError` |
| `auth.credential.missing` | 401 | `AuthCredentialMissingError` |
| `auth.credential.invalid` | 401 | `AuthCredentialInvalidError` |
| `auth.credential.expired` | 401 | `AuthCredentialExpiredError` |
| `auth.credential.revoked` | 401 | `AuthCredentialRevokedError` |
| `auth.right.missing` | 403 | `AuthRightMissingError` |
| `auth.email.unconfirmed` | 403 | `AuthEmailUnconfirmedError` |
| `auth.session.refused` | 403 | `AuthSessionRefusedError` |
| `auth.api-key.organization-not-allowed` | 403 | `AuthApiKeyOrganizationNotAllowedError` |
| `auth.session.required` | 403 | `AuthSessionRequiredError` |
| `auth.step-up.required` | 403 | `AuthStepUpRequiredError` |
| `auth.api-key.limit-reached` | 409 | `AuthApiKeyLimitReachedError` |
| `articles.barcode.duplicate` | 409 | `ArticleBarcodeDuplicateError` |
| `articles.barcode.outside-company-prefix` | 422 | `ArticleBarcodeOutsideCompanyPrefixError` |
| `crm.company.identifier-required` | 422 | `CrmCompanyIdentifierRequiredError` |
| `crm.company.invalid-identifier` | 422 | `CrmCompanyInvalidIdentifierError` |
| `crm.company.invalid-siret` | 422 | `CrmCompanyInvalidSiretError` |
| `crm.company.accounting-number-taken` | 409 | `CrmCompanyAccountingNumberTakenError` |
| `crm.postal-address.referenced` | 409 | `CrmPostalAddressReferencedError` |
| `billing.invoice.not-a-draft` | 409 | `BillingInvoiceNotADraftError` |
| `billing.invoice.stripe-imported` | 409 | `BillingInvoiceStripeImportedError` |
| `billing.invoice.foreign-article` | 422 | `BillingInvoiceForeignArticleError` |
| `billing.invoice.out-of-scope-reference` | 422 | `BillingInvoiceOutOfScopeReferenceError` |
| `billing.invoice.partial-credit-note` | 409 | `BillingInvoicePartialCreditNoteError` |
| `billing.invoice.facturx-unavailable` | 409 | `BillingInvoiceFacturxUnavailableError` |
| `billing.invoice.not-payable` | 409 | `BillingInvoiceNotPayableError` |
| `billing.invoice.already-paid` | 409 | `BillingInvoiceAlreadyPaidError` |
| `billing.invoice.credit-note-linked` | 409 | `BillingInvoiceCreditNoteLinkedError` |
| `billing.payment.not-removable` | 409 | `BillingPaymentNotRemovableError` |
| `billing.payment.stripe-collected` | 409 | `BillingPaymentStripeCollectedError` |
| `billing.invoice.not-creditable` | 409 | `BillingInvoiceNotCreditableError` |
| `billing.invoice.already-credited` | 409 | `BillingInvoiceAlreadyCreditedError` |
| `billing.invoice.deposit-deducted` | 409 | `BillingInvoiceDepositDeductedError` |
| `billing.invoice.einvoice-required` | 409 | `BillingInvoiceEinvoiceRequiredError` |
| `billing.invoice.recipient-unsubscribed` | — | `BillingInvoiceRecipientUnsubscribedError` |
| `billing.invoice.transition-refused` | 409 | `BillingInvoiceTransitionRefusedError` |
| `billing.invoice.generated-credit-note` | 409 | `BillingInvoiceGeneratedCreditNoteError` |
| `billing.invoice.not-editable` | 409 | `BillingInvoiceNotEditableError` |
| `billing.invoice.not-reinvoiceable` | 409 | `BillingInvoiceNotReinvoiceableError` |
| `billing.invoice.already-reinvoiced` | 409 | `BillingInvoiceAlreadyReinvoicedError` |
| `billing.invoice.not-a-credit-note` | 409 | `BillingInvoiceNotACreditNoteError` |
| `billing.invoice.correction-fixed` | 409 | `BillingInvoiceCorrectionFixedError` |
| `billing.invoice.not-correctable` | 409 | `BillingInvoiceNotCorrectableError` |
| `billing.invoice.not-duplicable` | — | `BillingInvoiceNotDuplicableError` |
| `billing.invoice.reinvoice-skipped` | — | `BillingInvoiceReinvoiceSkippedError` |
| `billing.invoice.reinvoice-conflict` | — | `BillingInvoiceReinvoiceConflictError` |
| `quotations.quotation.transition-refused` | 409 | `QuotationQuotationTransitionRefusedError` |
| `quotations.quotation.not-extendable` | 409 | `QuotationQuotationNotExtendableError` |
| `quotations.quotation.converted` | 409 | `QuotationQuotationConvertedError` |
| `quotations.quotation.already-invoiced` | 409 | `QuotationQuotationAlreadyInvoicedError` |
| `quotations.quotation.has-deposits` | 409 | `QuotationQuotationHasDepositsError` |
| `quotations.quotation.not-editable` | 409 | `QuotationQuotationNotEditableError` |
| `quotations.quotation.foreign-article` | 422 | `QuotationQuotationForeignArticleError` |
| `quotations.quotation.out-of-scope-reference` | 422 | `QuotationQuotationOutOfScopeReferenceError` |
| `quotations.quotation.recipient-unsubscribed` | — | `QuotationQuotationRecipientUnsubscribedError` |
| `orders.order.transition-refused` | 409 | `OrderOrderTransitionRefusedError` |
| `orders.order.not-deletable` | 409 | `OrderOrderNotDeletableError` |
| `orders.order.not-editable` | 409 | `OrderOrderNotEditableError` |
| `orders.order.foreign-article` | 422 | `OrderOrderForeignArticleError` |
| `orders.order.out-of-scope-reference` | 422 | `OrderOrderOutOfScopeReferenceError` |
| `orders.order.already-invoiced` | 409 | `OrderOrderAlreadyInvoicedError` |
| `orders.order.has-deposits` | 409 | `OrderOrderHasDepositsError` |
| `orders.order.shop-billed` | 409 | `OrderOrderShopBilledError` |
| `orders.order.recipient-unsubscribed` | — | `OrderOrderRecipientUnsubscribedError` |
| `delivery-notes.delivery-note.not-deletable` | 409 | `DeliveryNoteDeliveryNoteNotDeletableError` |
| `delivery-notes.delivery-note.not-editable` | 409 | `DeliveryNoteDeliveryNoteNotEditableError` |
| `delivery-notes.delivery-note.foreign-article` | 422 | `DeliveryNoteDeliveryNoteForeignArticleError` |
| `delivery-notes.delivery-note.out-of-scope-reference` | 422 | `DeliveryNoteDeliveryNoteOutOfScopeReferenceError` |
| `delivery-notes.delivery-note.already-invoiced` | 409 | `DeliveryNoteDeliveryNoteAlreadyInvoicedError` |
| `delivery-notes.delivery-note.billed-with-order` | 409 | `DeliveryNoteDeliveryNoteBilledWithOrderError` |
| `delivery-notes.delivery-note.deposit-draft-pending` | 409 | `DeliveryNoteDeliveryNoteDepositDraftPendingError` |
| `delivery-notes.delivery-note.recipient-unsubscribed` | — | `DeliveryNoteDeliveryNoteRecipientUnsubscribedError` |
| `delivery-notes.delivery-note.lot-blocked` | 409 | `DeliveryNoteDeliveryNoteLotBlockedError` |
| `expenses.expense.already-booked` | 409 | `ExpenseExpenseAlreadyBookedError` |
| `expenses.expense.refused` | 409 | `ExpenseExpenseRefusedError` |
| `expenses.expense.changed` | 409 | `ExpenseExpenseChangedError` |
| `expenses.expense.amount-mismatch` | 422 | `ExpenseExpenseAmountMismatchError` |
| `expenses.expense.missing-total` | 422 | `ExpenseExpenseMissingTotalError` |
| `expenses.expense.missing-euro-total` | 422 | `ExpenseExpenseMissingEuroTotalError` |
| `expenses.expense.reverse-charge-with-vat` | 422 | `ExpenseExpenseReverseChargeWithVatError` |
| `expenses.expense.vat-justification-missing` | 422 | `ExpenseExpenseVatJustificationMissingError` |
| `expenses.expense.duplicate-einvoice` | 409 | `ExpenseExpenseDuplicateEinvoiceError` |
| `expenses.expense.not-bookable` | 422 | `ExpenseExpenseNotBookableError` |
| `expenses.expense.reimbursed` | 409 | `ExpenseExpenseReimbursedError` |
| `expenses.expense.retained` | 409 | `ExpenseExpenseRetainedError` |
| `expenses.expense.duplicate` | 409 | `ExpenseExpenseDuplicateError` |
| `expenses.expense.type-not-allowed` | 415 | `ExpenseExpenseTypeNotAllowedError` |
| `expenses.expense.no-document` | 404 | `ExpenseExpenseNoDocumentError` |
| `expenses.expense.not-rotatable` | 415 | `ExpenseExpenseNotRotatableError` |
| `expenses.expense.image-too-large` | 413 | `ExpenseExpenseImageTooLargeError` |
| `expenses.expense.shared-demo-asset` | 409 | `ExpenseExpenseSharedDemoAssetError` |
| `expenses.reimbursement.plan-changed` | 409 | `ExpenseReimbursementPlanChangedError` |
| `expenses.reimbursement.claimant-account` | 422 | `ExpenseReimbursementClaimantAccountError` |
| `expenses.reimbursement.payer-account` | 422 | `ExpenseReimbursementPayerAccountError` |
| `expenses.reimbursement.bank-matched` | 409 | `ExpenseReimbursementBankMatchedError` |
| `expenses.mileage.trip-claimed` | 409 | `ExpenseMileageTripClaimedError` |
| `expenses.mileage.nothing-to-claim` | 409 | `ExpenseMileageNothingToClaimError` |
| `expenses.mileage.nothing-to-regularize` | 409 | `ExpenseMileageNothingToRegularizeError` |
| `expenses.mileage.changed` | 409 | `ExpenseMileageChangedError` |
| `expenses.inbound-mail.disabled` | 404 | `ExpenseInboundMailDisabledError` |
| `journal.journal-note.not-author` | 403 | `JournalJournalNoteNotAuthorError` |
| `journal.journal-note.empty` | 422 | `JournalJournalNoteEmptyError` |
| `journal.journal-note.source-deleted` | 409 | `JournalJournalNoteSourceDeletedError` |
| `journal.journal-note.source-ephemeral` | 409 | `JournalJournalNoteSourceEphemeralError` |
| `journal.journal-note.too-many-tags` | 422 | `JournalJournalNoteTooManyTagsError` |
| `journal.reaction.invalid-emoji` | 422 | `JournalReactionInvalidEmojiError` |
| `journal.attachment.type-not-allowed` | 415 | `JournalAttachmentTypeNotAllowedError` |
| `journal.attachment.file-too-large` | 413 | `JournalAttachmentFileTooLargeError` |
| `journal.attachment.storage-quota-exceeded` | 413 | `JournalAttachmentStorageQuotaExceededError` |
| `journal.attachment.demo-read-only` | 403 | `JournalAttachmentDemoReadOnlyError` |
| `journal.attachment.not-audio` | 422 | `JournalAttachmentNotAudioError` |
| `journal.attachment.expired` | 410 | `JournalAttachmentExpiredError` |
| `journal.attachment.no-transcript` | 404 | `JournalAttachmentNoTranscriptError` |
| `journal.attachment.not-note-author` | 403 | `JournalAttachmentNotNoteAuthorError` |
| `journal.attachment.not-rotatable` | 415 | `JournalAttachmentNotRotatableError` |
| `journal.attachment.image-too-large` | 413 | `JournalAttachmentImageTooLargeError` |
| `journal.attachment.shared-demo-asset` | 409 | `JournalAttachmentSharedDemoAssetError` |
| `journal.attachment.changed` | 409 | `JournalAttachmentChangedError` |
| `chat.channel.access-required` | 403 | `ChatChannelAccessRequiredError` |
| `chat.channel.join-required` | 403 | `ChatChannelJoinRequiredError` |
| `chat.channel.admin-required` | 403 | `ChatChannelAdminRequiredError` |
| `chat.channel.default-channel` | 409 | `ChatChannelDefaultChannelError` |
| `chat.channel.name-taken` | 409 | `ChatChannelNameTakenError` |
| `chat.channel.archived` | 409 | `ChatChannelArchivedError` |
| `chat.message.not-sender` | 403 | `ChatMessageNotSenderError` |
| `chat.message.system-message` | 409 | `ChatMessageSystemMessageError` |
| `chat.message.deleted` | 409 | `ChatMessageDeletedError` |
| `chat.message.edit-window-expired` | 409 | `ChatMessageEditWindowExpiredError` |
| `chat.message.empty` | 422 | `ChatMessageEmptyError` |
| `chat.message.consigned-in-journal` | 409 | `ChatMessageConsignedInJournalError` |
| `chat.message.own-message` | 422 | `ChatMessageOwnMessageError` |
| `chat.reaction.invalid-emoji` | 422 | `ChatReactionInvalidEmojiError` |
| `chat.block.self` | 422 | `ChatBlockSelfError` |
| `chat.attachment.type-not-allowed` | 415 | `ChatAttachmentTypeNotAllowedError` |
| `chat.attachment.file-too-large` | 413 | `ChatAttachmentFileTooLargeError` |
| `chat.attachment.storage-quota-exceeded` | 413 | `ChatAttachmentStorageQuotaExceededError` |
| `chat.attachment.demo-read-only` | 403 | `ChatAttachmentDemoReadOnlyError` |
| `chat.attachment.not-audio` | 422 | `ChatAttachmentNotAudioError` |
| `chat.attachment.expired` | 410 | `ChatAttachmentExpiredError` |
| `chat.attachment.no-transcript` | 404 | `ChatAttachmentNoTranscriptError` |
| `chat.attachment.not-sender` | 403 | `ChatAttachmentNotSenderError` |
| `chat.attachment.not-rotatable` | 415 | `ChatAttachmentNotRotatableError` |
| `chat.attachment.image-too-large` | 413 | `ChatAttachmentImageTooLargeError` |
| `chat.attachment.shared-demo-asset` | 409 | `ChatAttachmentSharedDemoAssetError` |
| `chat.attachment.changed` | 409 | `ChatAttachmentChangedError` |
| `accounting.ledger.tag-scoped` | 403 | `AccountingLedgerTagScopedError` |
| `accounting.ledger.incomplete` | 409 | `AccountingLedgerIncompleteError` |
| `accounting.report.period-spans-fiscal-years` | 422 | `AccountingReportPeriodSpansFiscalYearsError` |
| `accounting.report.too-large` | 422 | `AccountingReportTooLargeError` |
| `einvoicing.organization.paid-plan-required` | 402 | `EinvoicingOrganizationPaidPlanRequiredError` |
| `einvoicing.organization.not-subject` | 409 | `EinvoicingOrganizationNotSubjectError` |
| `einvoicing.connection.not-connected` | 409 | `EinvoicingConnectionNotConnectedError` |
| `einvoicing.routing-address.not-published` | 422 | `EinvoicingRoutingAddressNotPublishedError` |
| `einvoicing.einvoice.not-eligible` | 409 | `EinvoicingEinvoiceNotEligibleError` |
| `einvoicing.einvoice.not-retryable` | 409 | `EinvoicingEinvoiceNotRetryableError` |
| `einvoicing.einvoice.credit-note-reference-missing` | 409 | `EinvoicingEinvoiceCreditNoteReferenceMissingError` |
| `einvoicing.incoming-einvoice.already-settled` | 409 | `EinvoicingIncomingEinvoiceAlreadySettledError` |
| `einvoicing.incoming-einvoice.not-on-platform` | 409 | `EinvoicingIncomingEinvoiceNotOnPlatformError` |
| `einvoicing.incoming-einvoice.not-accepted` | 409 | `EinvoicingIncomingEinvoiceNotAcceptedError` |
| `payments.account.not-connected` | 409 | `PaymentAccountNotConnectedError` |
| `payments.account.demo` | 409 | `PaymentAccountDemoError` |
| `payments.account.suspended` | 409 | `PaymentAccountSuspendedError` |
| `payments.collection.disabled` | 409 | `PaymentCollectionDisabledError` |
| `payments.collection.paused` | 409 | `PaymentCollectionPausedError` |
| `payments.plan.collection-required` | 402 | `PaymentPlanCollectionRequiredError` |
| `payments.mandate.missing` | 409 | `PaymentMandateMissingError` |
| `payments.mandate.foreign-iban` | 409 | `PaymentMandateForeignIbanError` |
| `payments.mandate.invitations-throttled` | 429 | `PaymentMandateInvitationsThrottledError` |
| `payments.debit.not-debitable` | 409 | `PaymentDebitNotDebitableError` |
| `payments.debit.nothing-due` | 409 | `PaymentDebitNothingDueError` |
| `payments.debit.below-minimum` | 409 | `PaymentDebitBelowMinimumError` |
| `payments.debit.above-maximum` | 409 | `PaymentDebitAboveMaximumError` |
| `payments.debit.quota-reached` | 409 | `PaymentDebitQuotaReachedError` |
| `payments.refund.nothing-to-refund` | 409 | `PaymentRefundNothingToRefundError` |

## Idempotency, retries, concurrency

- Operations that accept `Idempotency-Key` get one generated per call, reused by its retries: a create
  retried after a network error never creates twice. Pass `idempotencyKey = Some(…)` to choose it.
  `lastResponse.map(_.idempotentReplayed)` tells a replay.
- Retries (`maxRetries`, 2 by default): network errors and 5xx when the call is safe to repeat (`GET`, `PUT`,
  `DELETE`, or a write with an idempotency key); 429 always, after `Retry-After` (seconds or an HTTP date;
  more than 60 s is not waited for: the error is thrown with its `retryAfter`); backoff with jitter.
- Every single resource comes with its `etag`. Pass `IfMatch(resource)` or `IfMatch(etag)` to `update` /
  `delete`: if someone changed it since, the call throws `CorePreconditionFailedError` (412) and changes
  nothing. (`copy()` gives a case class without its etag.)

## Versioning

Each SDK release pins the contract date it was generated against (`Version.api`, `2026-11-21` here) and
sends it as `Myle-API-Version`: an API change never changes what this code receives. When the API answers an
operation with an older behavior (`Deprecation`, `Sunset`), `onDeprecation` is called once per operation and
client (a `System.Logger` warning by default).

## Methods

### `client.rights`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /rights` | List the rights |

### `client.articles`

| Method | HTTP | Summary |
|---|---|---|
| `search()` | `GET /articles` | Search the articles across organizations |

### `client.companies`

| Method | HTTP | Summary |
|---|---|---|
| `search()` | `GET /companies` | Search the companies across organizations |

### `client.invoices`

| Method | HTTP | Summary |
|---|---|---|
| `search()` | `GET /invoices` | Search the invoices across organizations |

### `client.quotations`

| Method | HTTP | Summary |
|---|---|---|
| `search()` | `GET /quotations` | Search the quotations across organizations |

### `client.orders`

| Method | HTTP | Summary |
|---|---|---|
| `search()` | `GET /orders` | Search the orders across organizations |

### `client.deliveryNotes`

| Method | HTTP | Summary |
|---|---|---|
| `search()` | `GET /delivery-notes` | Search the delivery notes across organizations |

### `client.me`

| Method | HTTP | Summary |
|---|---|---|
| `get()` | `GET /me` | Get the signed-in user |

### `client.me.apiKeys`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /me/api-keys` | List my API keys |
| `create()` | `POST /me/api-keys` | Create a user key |
| `get(apiKeyId)` | `GET /me/api-keys/{apiKeyId}` | Get one of my API keys |
| `revoke(apiKeyId)` | `DELETE /me/api-keys/{apiKeyId}` | Revoke one of my API keys |
| `update(apiKeyId)` | `PATCH /me/api-keys/{apiKeyId}` | Change one of my API keys |
| `rotate(apiKeyId)` | `POST /me/api-keys/{apiKeyId}/rotate` | Rotate one of my API keys |

### `client.me.journal`

| Method | HTTP | Summary |
|---|---|---|
| `getUnreadSummary()` | `GET /me/journal/unread-summary` | Count what the caller has not read in the journals |

### `client.me.chat`

| Method | HTTP | Summary |
|---|---|---|
| `getMeUnreadSummary()` | `GET /me/chat/unread-summary` | Count what the caller has not read in the discussions |
| `getMeInbox()` | `GET /me/chat/inbox` | Get what is waiting for the caller |

### `client.me.chat.blockedUsers`

| Method | HTTP | Summary |
|---|---|---|
| `getMe()` | `GET /me/chat/blocked-users` | List the people the caller blocked |
| `blockChatUser(userId)` | `PUT /me/chat/blocked-users/{userId}` | Block a person |
| `unblockChatUser(userId)` | `DELETE /me/chat/blocked-users/{userId}` | Unblock a person |

### `client.me.chatMessages`

| Method | HTTP | Summary |
|---|---|---|
| `getMe()` | `GET /me/chat-messages` | Search the messages of all the caller's channels |

### `client.me.chatChannels`

| Method | HTTP | Summary |
|---|---|---|
| `getMe()` | `GET /me/chat-channels` | List the caller's channels |
| `getMeChatChannel(chatChannelId)` | `GET /me/chat-channels/{chatChannelId}` | Get a channel |
| `updateMe(chatChannelId)` | `PATCH /me/chat-channels/{chatChannelId}` | Edit a channel |
| `archive(chatChannelId)` | `POST /me/chat-channels/{chatChannelId}/archive` | Archive a channel |
| `unarchive(chatChannelId)` | `POST /me/chat-channels/{chatChannelId}/unarchive` | Restore an archived channel |
| `join(chatChannelId)` | `POST /me/chat-channels/{chatChannelId}/join` | Join a public channel |
| `leave(chatChannelId)` | `POST /me/chat-channels/{chatChannelId}/leave` | Leave a channel |
| `setNotificationLevel(chatChannelId)` | `PUT /me/chat-channels/{chatChannelId}/notification-level` | Set the notification level of a channel |
| `markRead(chatChannelId)` | `POST /me/chat-channels/{chatChannelId}/mark-read` | Mark a channel read |
| `signalChatTyping(chatChannelId)` | `POST /me/chat-channels/{chatChannelId}/typing` | Say the caller is typing in a channel |

### `client.me.chatChannels.members`

| Method | HTTP | Summary |
|---|---|---|
| `add(chatChannelId, userId)` | `PUT /me/chat-channels/{chatChannelId}/members/{userId}` | Add a member to a channel |
| `remove(chatChannelId, userId)` | `DELETE /me/chat-channels/{chatChannelId}/members/{userId}` | Remove a member from a channel |

### `client.me.chatChannels.readReceipts`

| Method | HTTP | Summary |
|---|---|---|
| `list(chatChannelId)` | `GET /me/chat-channels/{chatChannelId}/read-receipts` | List who has read a channel |

### `client.me.chatChannels.activity`

| Method | HTTP | Summary |
|---|---|---|
| `list(chatChannelId)` | `GET /me/chat-channels/{chatChannelId}/activity` | Count the messages per day |

### `client.me.chatChannels.messages`

| Method | HTTP | Summary |
|---|---|---|
| `listChat(chatChannelId)` | `GET /me/chat-channels/{chatChannelId}/messages` | List a channel's messages |
| `createChat(chatChannelId)` | `POST /me/chat-channels/{chatChannelId}/messages` | Write a message |
| `getChat(chatChannelId, chatMessageId)` | `GET /me/chat-channels/{chatChannelId}/messages/{chatMessageId}` | Get a message |
| `deleteChat(chatChannelId, chatMessageId)` | `DELETE /me/chat-channels/{chatChannelId}/messages/{chatMessageId}` | Delete a message |
| `updateChat(chatChannelId, chatMessageId)` | `PATCH /me/chat-channels/{chatChannelId}/messages/{chatMessageId}` | Edit a message |
| `reportChat(chatChannelId, chatMessageId)` | `POST /me/chat-channels/{chatChannelId}/messages/{chatMessageId}/report` | Report a message |
| `getChatLinkPreview(chatChannelId, chatMessageId)` | `GET /me/chat-channels/{chatChannelId}/messages/{chatMessageId}/link-preview` | Get the card of a link in a message |
| `getChatThread(chatChannelId, chatMessageId)` | `GET /me/chat-channels/{chatChannelId}/messages/{chatMessageId}/thread` | Get a thread |
| `followChatThread(chatChannelId, chatMessageId)` | `POST /me/chat-channels/{chatChannelId}/messages/{chatMessageId}/follow-thread` | Follow a thread |
| `unfollowChatThread(chatChannelId, chatMessageId)` | `POST /me/chat-channels/{chatChannelId}/messages/{chatMessageId}/unfollow-thread` | Stop following a thread |
| `markChatThreadRead(chatChannelId, chatMessageId)` | `POST /me/chat-channels/{chatChannelId}/messages/{chatMessageId}/mark-thread-read` | Mark a thread read |

### `client.me.chatChannels.messages.reactions`

| Method | HTTP | Summary |
|---|---|---|
| `addChatMessage(chatChannelId, chatMessageId, reactionId)` | `PUT /me/chat-channels/{chatChannelId}/messages/{chatMessageId}/reactions/{reactionId}` | React to a message |
| `removeChatMessage(chatChannelId, chatMessageId, reactionId)` | `DELETE /me/chat-channels/{chatChannelId}/messages/{chatMessageId}/reactions/{reactionId}` | Take back a reaction to a message |

### `client.me.chatChannels.attachments`

| Method | HTTP | Summary |
|---|---|---|
| `uploadChat(chatChannelId)` | `POST /me/chat-channels/{chatChannelId}/attachments` | Upload a file to a channel |
| `deleteChat(chatChannelId, chatAttachmentId)` | `DELETE /me/chat-channels/{chatChannelId}/attachments/{chatAttachmentId}` | Cancel an upload |
| `getChatTranscript(chatChannelId, chatAttachmentId)` | `GET /me/chat-channels/{chatChannelId}/attachments/{chatAttachmentId}/transcript` | Read the transcript of a voice note |
| `requestChatTranscript(chatChannelId, chatAttachmentId)` | `POST /me/chat-channels/{chatChannelId}/attachments/{chatAttachmentId}/transcript` | Transcribe a voice note |
| `rotateChat(chatChannelId, chatAttachmentId)` | `POST /me/chat-channels/{chatChannelId}/attachments/{chatAttachmentId}/rotate` | Rotate a photo of a message |

### `client.me.presence`

| Method | HTTP | Summary |
|---|---|---|
| `setMe()` | `PUT /me/presence` | Declare a device's presence |
| `getMeSettings()` | `GET /me/presence/settings` | Get the caller's presence settings |
| `updateMeSettings()` | `PATCH /me/presence/settings` | Change the caller's presence settings |

### `client.organization("organization_…")`

| Method | HTTP | Summary |
|---|---|---|
| `get()` | `GET /organizations/{id}` | Get an organization |

### `client.organization("organization_…").apiKeys`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/api-keys` | List the organization's API keys |
| `create()` | `POST /organizations/{id}/api-keys` | Create an organization key |
| `get(apiKeyId)` | `GET /organizations/{id}/api-keys/{apiKeyId}` | Get one of the organization's API keys |
| `revoke(apiKeyId)` | `DELETE /organizations/{id}/api-keys/{apiKeyId}` | Revoke one of the organization's API keys |
| `update(apiKeyId)` | `PATCH /organizations/{id}/api-keys/{apiKeyId}` | Change one of the organization's API keys |
| `rotate(apiKeyId)` | `POST /organizations/{id}/api-keys/{apiKeyId}/rotate` | Rotate one of the organization's API keys |

### `client.organization("organization_…").articles`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/articles` | List the articles |
| `create()` | `POST /organizations/{id}/articles` | Create an article |
| `listTags()` | `GET /organizations/{id}/articles/tags` | List the articles' tags |
| `get(articleId)` | `GET /organizations/{id}/articles/{articleId}` | Get an article |
| `delete(articleId)` | `DELETE /organizations/{id}/articles/{articleId}` | Delete an article |
| `update(articleId)` | `PATCH /organizations/{id}/articles/{articleId}` | Change an article |
| `getNeighbors(articleId)` | `GET /organizations/{id}/articles/{articleId}/neighbors` | Get an article's neighbors in the list |

### `client.organization("organization_…").articles.barcodes`

| Method | HTTP | Summary |
|---|---|---|
| `create(articleId)` | `POST /organizations/{id}/articles/{articleId}/barcodes` | Add a barcode to an article |
| `get(articleId, barcodeId)` | `GET /organizations/{id}/articles/{articleId}/barcodes/{barcodeId}` | Get a barcode of an article |
| `delete(articleId, barcodeId)` | `DELETE /organizations/{id}/articles/{articleId}/barcodes/{barcodeId}` | Remove a barcode from an article |
| `update(articleId, barcodeId)` | `PATCH /organizations/{id}/articles/{articleId}/barcodes/{barcodeId}` | Change a barcode of an article |

### `client.organization("organization_…").companies`

| Method | HTTP | Summary |
|---|---|---|
| `listTags()` | `GET /organizations/{id}/companies/tags` | List the companies' tags |
| `getNeighbors(companyId)` | `GET /organizations/{id}/companies/{companyId}/neighbors` | Get a company's neighbors in a list |
| `list()` | `GET /organizations/{id}/companies` | List the companies |
| `create()` | `POST /organizations/{id}/companies` | Create a company |
| `get(companyId)` | `GET /organizations/{id}/companies/{companyId}` | Get a company |
| `delete(companyId)` | `DELETE /organizations/{id}/companies/{companyId}` | Delete a company |
| `update(companyId)` | `PATCH /organizations/{id}/companies/{companyId}` | Change a company |
| `getEinvoicingRouting(companyId)` | `GET /organizations/{id}/companies/{companyId}/einvoicing-routing` | Get a customer's e-invoicing routing |
| `replaceEinvoicingRouting(companyId)` | `PUT /organizations/{id}/companies/{companyId}/einvoicing-routing` | Choose a customer's electronic address |
| `getSepaMandate(companyId)` | `GET /organizations/{id}/companies/{companyId}/sepa-mandate` | Get a customer's SEPA mandate |

### `client.organization("organization_…").companies.emailAddresses`

| Method | HTTP | Summary |
|---|---|---|
| `create(companyId)` | `POST /organizations/{id}/companies/{companyId}/email-addresses` | Add an e-mail address to a company |
| `delete(companyId, companyEmailAddressId)` | `DELETE /organizations/{id}/companies/{companyId}/email-addresses/{companyEmailAddressId}` | Remove an e-mail address from a company |
| `update(companyId, companyEmailAddressId)` | `PATCH /organizations/{id}/companies/{companyId}/email-addresses/{companyEmailAddressId}` | Change an e-mail address of a company |
| `resubscribe(companyId, companyEmailAddressId)` | `POST /organizations/{id}/companies/{companyId}/email-addresses/{companyEmailAddressId}/resubscribe` | Subscribe an e-mail address of a company again |

### `client.organization("organization_…").companies.postalAddresses`

| Method | HTTP | Summary |
|---|---|---|
| `create(companyId)` | `POST /organizations/{id}/companies/{companyId}/postal-addresses` | Add a postal address to a company |
| `get(companyId, postalAddressId)` | `GET /organizations/{id}/companies/{companyId}/postal-addresses/{postalAddressId}` | Get a postal address of a company |
| `delete(companyId, postalAddressId)` | `DELETE /organizations/{id}/companies/{companyId}/postal-addresses/{postalAddressId}` | Remove a postal address from a company |
| `update(companyId, postalAddressId)` | `PATCH /organizations/{id}/companies/{companyId}/postal-addresses/{postalAddressId}` | Change a postal address of a company |

### `client.organization("organization_…").companies.sepaMandate`

| Method | HTTP | Summary |
|---|---|---|
| `createInvitation(companyId)` | `POST /organizations/{id}/companies/{companyId}/sepa-mandate/invitation` | Invite a customer to sign a SEPA mandate |
| `revoke(companyId)` | `POST /organizations/{id}/companies/{companyId}/sepa-mandate/revoke` | Revoke a customer's SEPA mandate |

### `client.organization("organization_…").invoices`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/invoices` | List the invoices |
| `create()` | `POST /organizations/{id}/invoices` | Create a draft invoice |
| `listTags()` | `GET /organizations/{id}/invoices/tags` | List the invoices' tags |
| `getEligibility()` | `GET /organizations/{id}/invoices/eligibility` | Count what each batch would act on |
| `get(invoiceId)` | `GET /organizations/{id}/invoices/{invoiceId}` | Get an invoice |
| `downloadPdf(invoiceId)` | `GET /organizations/{id}/invoices/{invoiceId}` (`Accept: application/pdf`) | Get an invoice as a PDF file |
| `delete(invoiceId)` | `DELETE /organizations/{id}/invoices/{invoiceId}` | Delete a draft invoice |
| `update(invoiceId)` | `PATCH /organizations/{id}/invoices/{invoiceId}` | Change a draft invoice |
| `getNeighbors(invoiceId)` | `GET /organizations/{id}/invoices/{invoiceId}/neighbors` | Get an invoice's neighbors in the list |
| `validate(invoiceId)` | `POST /organizations/{id}/invoices/{invoiceId}/validate` | Validate an invoice |
| `batchValidate()` | `POST /organizations/{id}/invoices/batch-validate` | Validate several invoices |
| `batchShare()` | `POST /organizations/{id}/invoices/batch-share` | Mark several invoices as handed to their customers |
| `batchCreatePayments()` | `POST /organizations/{id}/invoices/batch-payments` | Record payments on several invoices |
| `batchCreateCreditNotes()` | `POST /organizations/{id}/invoices/batch-credit-notes` | Cancel several invoices with credit notes |
| `batchDuplicate()` | `POST /organizations/{id}/invoices/batch-duplicate` | Duplicate several invoices as drafts |
| `send(invoiceId)` | `POST /organizations/{id}/invoices/{invoiceId}/send` | Send an invoice by e-mail |
| `edit(invoiceId)` | `POST /organizations/{id}/invoices/{invoiceId}/edit` | Change a draft's lines, customer or description |
| `getEditability(invoiceId)` | `GET /organizations/{id}/invoices/{invoiceId}/editability` | Tell whether a draft can still be changed |
| `share(invoiceId)` | `POST /organizations/{id}/invoices/{invoiceId}/share` | Mark an invoice as handed to its customer |
| `markLost(invoiceId)` | `POST /organizations/{id}/invoices/{invoiceId}/mark-lost` | Write an invoice off as lost |
| `unpay(invoiceId)` | `POST /organizations/{id}/invoices/{invoiceId}/unpay` | Take an invoice back to unpaid |
| `reinvoice(invoiceId)` | `POST /organizations/{id}/invoices/{invoiceId}/reinvoice` | Re-bill a credit note as a new draft |
| `setCorrectedInvoice(invoiceId)` | `POST /organizations/{id}/invoices/{invoiceId}/set-corrected-invoice` | Name the invoice a credit note corrects |
| `getEinvoice(invoiceId)` | `GET /organizations/{id}/invoices/{invoiceId}/einvoice` | Get an invoice's e-invoice |
| `submitEinvoice(invoiceId)` | `POST /organizations/{id}/invoices/{invoiceId}/submit-einvoice` | Submit an invoice through the e-invoicing network |
| `debit(invoiceId)` | `POST /organizations/{id}/invoices/{invoiceId}/debit` | Debit an invoice by SEPA |
| `refund(invoiceId)` | `POST /organizations/{id}/invoices/{invoiceId}/refund` | Refund an invoice's Stripe payments |
| `getPaymentStatus(invoiceId)` | `GET /organizations/{id}/invoices/{invoiceId}/payment-status` | Get an invoice's payment status |

### `client.organization("organization_…").invoices.creditNotes`

| Method | HTTP | Summary |
|---|---|---|
| `create(invoiceId)` | `POST /organizations/{id}/invoices/{invoiceId}/credit-notes` | Cancel an invoice with a credit note |

### `client.organization("organization_…").invoices.correctableInvoices`

| Method | HTTP | Summary |
|---|---|---|
| `list(invoiceId)` | `GET /organizations/{id}/invoices/{invoiceId}/correctable-invoices` | List the invoices a credit note can correct |

### `client.organization("organization_…").invoices.statusHistory`

| Method | HTTP | Summary |
|---|---|---|
| `list(invoiceId)` | `GET /organizations/{id}/invoices/{invoiceId}/status-history` | List an invoice's status history |

### `client.organization("organization_…").invoices.payments`

| Method | HTTP | Summary |
|---|---|---|
| `list(invoiceId)` | `GET /organizations/{id}/invoices/{invoiceId}/payments` | List an invoice's payments |
| `create(invoiceId)` | `POST /organizations/{id}/invoices/{invoiceId}/payments` | Record a payment on an invoice |
| `get(invoiceId, paymentId)` | `GET /organizations/{id}/invoices/{invoiceId}/payments/{paymentId}` | Get a payment of an invoice |
| `delete(invoiceId, paymentId)` | `DELETE /organizations/{id}/invoices/{invoiceId}/payments/{paymentId}` | Remove a payment of an invoice |

### `client.organization("organization_…").quotations`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/quotations` | List the quotations |
| `create()` | `POST /organizations/{id}/quotations` | Create a quotation |
| `listTags()` | `GET /organizations/{id}/quotations/tags` | List the quotations' tags |
| `getEligibility()` | `GET /organizations/{id}/quotations/eligibility` | Count what each batch would act on |
| `get(quotationId)` | `GET /organizations/{id}/quotations/{quotationId}` | Get a quotation |
| `downloadPdf(quotationId)` | `GET /organizations/{id}/quotations/{quotationId}` (`Accept: application/pdf`) | Get a quotation as a PDF file |
| `delete(quotationId)` | `DELETE /organizations/{id}/quotations/{quotationId}` | Delete a quotation |
| `update(quotationId)` | `PATCH /organizations/{id}/quotations/{quotationId}` | Change a quotation |
| `getNeighbors(quotationId)` | `GET /organizations/{id}/quotations/{quotationId}/neighbors` | Get a quotation's neighbors in the list |
| `edit(quotationId)` | `POST /organizations/{id}/quotations/{quotationId}/edit` | Change a quotation's lines, customer or description |
| `getEditability(quotationId)` | `GET /organizations/{id}/quotations/{quotationId}/editability` | Tell whether a quotation can still be changed |
| `share(quotationId)` | `POST /organizations/{id}/quotations/{quotationId}/share` | Mark a quotation as handed to its customer |
| `approve(quotationId)` | `POST /organizations/{id}/quotations/{quotationId}/approve` | Record that the customer accepted a quotation |
| `batchShare()` | `POST /organizations/{id}/quotations/batch-share` | Mark several quotations as handed to their customers |
| `batchApprove()` | `POST /organizations/{id}/quotations/batch-approve` | Record that customers accepted several quotations |
| `batchOrder()` | `POST /organizations/{id}/quotations/batch-order` | Turn several accepted quotations into orders |
| `cancel(quotationId)` | `POST /organizations/{id}/quotations/{quotationId}/cancel` | Cancel a quotation (refused or withdrawn) |
| `extend(quotationId)` | `POST /organizations/{id}/quotations/{quotationId}/extend` | Extend a quotation's validity |
| `order(quotationId)` | `POST /organizations/{id}/quotations/{quotationId}/order` | Turn an accepted quotation into an order |
| `invoice(quotationId)` | `POST /organizations/{id}/quotations/{quotationId}/invoice` | Bill an accepted quotation |
| `send(quotationId)` | `POST /organizations/{id}/quotations/{quotationId}/send` | Send a quotation by e-mail |

### `client.organization("organization_…").quotations.statusHistory`

| Method | HTTP | Summary |
|---|---|---|
| `list(quotationId)` | `GET /organizations/{id}/quotations/{quotationId}/status-history` | List a quotation's status history |

### `client.organization("organization_…").orders`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/orders` | List the orders |
| `create()` | `POST /organizations/{id}/orders` | Create an order |
| `listTags()` | `GET /organizations/{id}/orders/tags` | List the orders' tags |
| `getEligibility()` | `GET /organizations/{id}/orders/eligibility` | Count what each batch would act on |
| `get(orderId)` | `GET /organizations/{id}/orders/{orderId}` | Get an order |
| `downloadPdf(orderId)` | `GET /organizations/{id}/orders/{orderId}` (`Accept: application/pdf`) | Get an order as a PDF file |
| `delete(orderId)` | `DELETE /organizations/{id}/orders/{orderId}` | Delete an order |
| `update(orderId)` | `PATCH /organizations/{id}/orders/{orderId}` | Change an order |
| `getNeighbors(orderId)` | `GET /organizations/{id}/orders/{orderId}/neighbors` | Get an order's neighbors in the list |
| `edit(orderId)` | `POST /organizations/{id}/orders/{orderId}/edit` | Change an order's lines, customer, delivery address or description |
| `getEditability(orderId)` | `GET /organizations/{id}/orders/{orderId}/editability` | Tell whether an order can still be changed |
| `share(orderId)` | `POST /organizations/{id}/orders/{orderId}/share` | Mark an order as handed to its customer |
| `approve(orderId)` | `POST /organizations/{id}/orders/{orderId}/approve` | Record that the customer confirmed an order |
| `markWaitingForDelivery(orderId)` | `POST /organizations/{id}/orders/{orderId}/mark-waiting-for-delivery` | Mark an order as prepared, waiting for its delivery |
| `cancel(orderId)` | `POST /organizations/{id}/orders/{orderId}/cancel` | Cancel an order |
| `batchShare()` | `POST /organizations/{id}/orders/batch-share` | Mark several orders as handed to their customers |
| `batchApprove()` | `POST /organizations/{id}/orders/batch-approve` | Record that customers confirmed several orders |
| `getStockAvailability(orderId)` | `GET /organizations/{id}/orders/{orderId}/stock-availability` | List the stocks an order's goods can leave from |
| `deliver(orderId)` | `POST /organizations/{id}/orders/{orderId}/deliver` | Deliver an order: make its delivery note |
| `invoice(orderId)` | `POST /organizations/{id}/orders/{orderId}/invoice` | Bill an order |
| `send(orderId)` | `POST /organizations/{id}/orders/{orderId}/send` | Send an order by e-mail |

### `client.organization("organization_…").orders.statusHistory`

| Method | HTTP | Summary |
|---|---|---|
| `list(orderId)` | `GET /organizations/{id}/orders/{orderId}/status-history` | List an order's status history |

### `client.organization("organization_…").deliveryNotes`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/delivery-notes` | List the delivery notes |
| `create()` | `POST /organizations/{id}/delivery-notes` | Create a delivery note |
| `listTags()` | `GET /organizations/{id}/delivery-notes/tags` | List the delivery notes' tags |
| `batchInvoice()` | `POST /organizations/{id}/delivery-notes/batch-invoice` | Bill several delivery notes: one invoice per customer |
| `get(deliveryNoteId)` | `GET /organizations/{id}/delivery-notes/{deliveryNoteId}` | Get a delivery note |
| `downloadPdf(deliveryNoteId)` | `GET /organizations/{id}/delivery-notes/{deliveryNoteId}` (`Accept: application/pdf`) | Get a delivery note as a PDF file |
| `delete(deliveryNoteId)` | `DELETE /organizations/{id}/delivery-notes/{deliveryNoteId}` | Delete a delivery note |
| `update(deliveryNoteId)` | `PATCH /organizations/{id}/delivery-notes/{deliveryNoteId}` | Change a delivery note |
| `getNeighbors(deliveryNoteId)` | `GET /organizations/{id}/delivery-notes/{deliveryNoteId}/neighbors` | Get a delivery note's neighbors in the list |
| `edit(deliveryNoteId)` | `POST /organizations/{id}/delivery-notes/{deliveryNoteId}/edit` | Change a delivery note's lines, customer, date or description |
| `getEditability(deliveryNoteId)` | `GET /organizations/{id}/delivery-notes/{deliveryNoteId}/editability` | Tell whether a delivery note can still be changed |
| `invoice(deliveryNoteId)` | `POST /organizations/{id}/delivery-notes/{deliveryNoteId}/invoice` | Bill a delivery note |
| `send(deliveryNoteId)` | `POST /organizations/{id}/delivery-notes/{deliveryNoteId}/send` | Send a delivery note by e-mail |

### `client.organization("organization_…").deliveryNotes.statusHistory`

| Method | HTTP | Summary |
|---|---|---|
| `list(deliveryNoteId)` | `GET /organizations/{id}/delivery-notes/{deliveryNoteId}/status-history` | List a delivery note's status history |

### `client.organization("organization_…").deliveryModes`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/delivery-modes` | List the delivery modes |
| `get(deliveryModeId)` | `GET /organizations/{id}/delivery-modes/{deliveryModeId}` | Get a delivery mode |

### `client.organization("organization_…").expenses`

| Method | HTTP | Summary |
|---|---|---|
| `listPaidWithOptions()` | `GET /organizations/{id}/expenses/paid-with-options` | List the cards an expense can be paid with |
| `list()` | `GET /organizations/{id}/expenses` | List the expenses |
| `create()` | `POST /organizations/{id}/expenses` | Create an expense |
| ``import`()` | `POST /organizations/{id}/expenses/import` | Make expenses from a document |
| `listSupplierSuggestions()` | `GET /organizations/{id}/expenses/supplier-suggestions` | List the supplier suggestions of the expense form |
| `get(expenseId)` | `GET /organizations/{id}/expenses/{expenseId}` | Get an expense |
| `delete(expenseId)` | `DELETE /organizations/{id}/expenses/{expenseId}` | Delete an expense |
| `update(expenseId)` | `PATCH /organizations/{id}/expenses/{expenseId}` | Correct an expense |
| `getNeighbors(expenseId)` | `GET /organizations/{id}/expenses/{expenseId}/neighbors` | Get an expense's neighbors in the list |
| `submit(expenseId)` | `POST /organizations/{id}/expenses/{expenseId}/submit` | Submit an expense for review |
| `approve(expenseId)` | `POST /organizations/{id}/expenses/{expenseId}/approve` | Approve an expense: book it to the ledger |
| `refuse(expenseId)` | `POST /organizations/{id}/expenses/{expenseId}/refuse` | Refuse an expense |
| `reextract(expenseId)` | `POST /organizations/{id}/expenses/{expenseId}/reextract` | Read an expense's document again |
| `getDocument(expenseId)` | `GET /organizations/{id}/expenses/{expenseId}/document` (`Accept: application/octet-stream`) | Download an expense's document |
| `rotateDocument(expenseId)` | `POST /organizations/{id}/expenses/{expenseId}/document/rotate` | Rotate the photo of a receipt |

### `client.organization("organization_…").expenses.claimants`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/expenses/claimants` | List the people who claim expenses |
| `get(userId)` | `GET /organizations/{id}/expenses/claimants/{userId}` | Get a claimant |
| `update(userId)` | `PATCH /organizations/{id}/expenses/claimants/{userId}` | Set a claimant up |
| `getSummary(userId)` | `GET /organizations/{id}/expenses/claimants/{userId}/summary` (`Accept: application/pdf`) | Download a person's monthly summary |

### `client.organization("organization_…").expenses.reimbursements`

| Method | HTTP | Summary |
|---|---|---|
| `preview()` | `POST /organizations/{id}/expenses/reimbursements/preview` | Preview a reimbursement |
| `list()` | `GET /organizations/{id}/expenses/reimbursements` | List the reimbursements |
| `create()` | `POST /organizations/{id}/expenses/reimbursements` | Reimburse expenses |
| `get(expenseReimbursementId)` | `GET /organizations/{id}/expenses/reimbursements/{expenseReimbursementId}` | Get a reimbursement |
| `cancel(expenseReimbursementId)` | `POST /organizations/{id}/expenses/reimbursements/{expenseReimbursementId}/cancel` | Cancel a reimbursement |

### `client.organization("organization_…").mileage`

| Method | HTTP | Summary |
|---|---|---|
| `getSummary()` | `GET /organizations/{id}/mileage/summary` | Get a person's year of allowances |
| `createClaim()` | `POST /organizations/{id}/mileage/claims` | Claim a month's allowance |
| `createRegularization()` | `POST /organizations/{id}/mileage/regularizations` | Regularize a year's allowances |

### `client.organization("organization_…").mileage.vehicles`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/mileage/vehicles` | List the vehicles |
| `create()` | `POST /organizations/{id}/mileage/vehicles` | Register a vehicle |
| `get(mileageVehicleId)` | `GET /organizations/{id}/mileage/vehicles/{mileageVehicleId}` | Get a vehicle |
| `update(mileageVehicleId)` | `PATCH /organizations/{id}/mileage/vehicles/{mileageVehicleId}` | Change a vehicle |

### `client.organization("organization_…").mileage.trips`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/mileage/trips` | List the trips |
| `create()` | `POST /organizations/{id}/mileage/trips` | Record a trip |
| `get(mileageTripId)` | `GET /organizations/{id}/mileage/trips/{mileageTripId}` | Get a trip |
| `delete(mileageTripId)` | `DELETE /organizations/{id}/mileage/trips/{mileageTripId}` | Delete a trip |
| `update(mileageTripId)` | `PATCH /organizations/{id}/mileage/trips/{mileageTripId}` | Correct a trip |

### `client.organization("organization_…").inboundMail`

| Method | HTTP | Summary |
|---|---|---|
| `get()` | `GET /organizations/{id}/inbound-mail` | Get the deposit mailbox |
| `regenerateAddress()` | `POST /organizations/{id}/inbound-mail/regenerate` | Make or replace the deposit address |
| `listMessages()` | `GET /organizations/{id}/inbound-mail/messages` | List the messages received |

### `client.organization("organization_…").inboundMail.senders`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/inbound-mail/senders` | List the trusted senders |
| `create()` | `POST /organizations/{id}/inbound-mail/senders` | Trust a sender |
| `delete(inboundMailSenderId)` | `DELETE /organizations/{id}/inbound-mail/senders/{inboundMailSenderId}` | Forget a sender |

### `client.organization("organization_…").journalNotes`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/journal-notes` | List the journal's notes |
| `create()` | `POST /organizations/{id}/journal-notes` | File a note in the journal |
| `listPinned()` | `GET /organizations/{id}/journal-notes/pinned` | List the pinned notes |
| `listTags()` | `GET /organizations/{id}/journal-notes/tags` | List the journal's tags |
| `listActivity()` | `GET /organizations/{id}/journal-notes/activity` | Count the notes per day |
| `listJournalReadReceipts()` | `GET /organizations/{id}/journal-notes/read-receipts` | List who has read the journal |
| `markJournalRead()` | `POST /organizations/{id}/journal-notes/mark-read` | Mark the journal read |
| `get(journalNoteId)` | `GET /organizations/{id}/journal-notes/{journalNoteId}` | Get a journal note |
| `delete(journalNoteId)` | `DELETE /organizations/{id}/journal-notes/{journalNoteId}` | Delete a journal note |
| `update(journalNoteId)` | `PATCH /organizations/{id}/journal-notes/{journalNoteId}` | Edit a journal note |
| `pin(journalNoteId)` | `POST /organizations/{id}/journal-notes/{journalNoteId}/pin` | Pin a journal note |
| `unpin(journalNoteId)` | `POST /organizations/{id}/journal-notes/{journalNoteId}/unpin` | Unpin a journal note |

### `client.organization("organization_…").journalNotes.revisions`

| Method | HTTP | Summary |
|---|---|---|
| `list(journalNoteId)` | `GET /organizations/{id}/journal-notes/{journalNoteId}/revisions` | List a journal note's prior versions |

### `client.organization("organization_…").journalNotes.reactions`

| Method | HTTP | Summary |
|---|---|---|
| `add(journalNoteId, reactionId)` | `PUT /organizations/{id}/journal-notes/{journalNoteId}/reactions/{reactionId}` | React to a journal note |
| `remove(journalNoteId, reactionId)` | `DELETE /organizations/{id}/journal-notes/{journalNoteId}/reactions/{reactionId}` | Take back a reaction to a journal note |

### `client.organization("organization_…").einvoicing`

| Method | HTTP | Summary |
|---|---|---|
| `get()` | `GET /organizations/{id}/einvoicing` | Get the organization's e-invoicing |
| `connect()` | `POST /organizations/{id}/einvoicing/connect` | Start connecting the organization to SuperPDP |
| `disconnect()` | `POST /organizations/{id}/einvoicing/disconnect` | Disconnect the organization from SuperPDP |
| `sync()` | `POST /organizations/{id}/einvoicing/sync` | Read the verification statuses from SuperPDP |
| `getAddress()` | `GET /organizations/{id}/einvoicing/address` | Get the organization's electronic address |
| `replaceAddress()` | `PUT /organizations/{id}/einvoicing/address` | Choose the organization's electronic address |

### `client.organization("organization_…").einvoices`

| Method | HTTP | Summary |
|---|---|---|
| `listOutgoingFailures()` | `GET /organizations/{id}/einvoices/outgoing-failures` | List the failed submissions |

### `client.organization("organization_…").incomingEinvoices`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/incoming-einvoices` | List the incoming e-invoices |
| `get(incomingEinvoiceId)` | `GET /organizations/{id}/incoming-einvoices/{incomingEinvoiceId}` | Get an incoming e-invoice |
| `downloadPdf(incomingEinvoiceId)` | `GET /organizations/{id}/incoming-einvoices/{incomingEinvoiceId}` (`Accept: application/pdf`) | Get an incoming e-invoice as a PDF file |
| `downloadXml(incomingEinvoiceId)` | `GET /organizations/{id}/incoming-einvoices/{incomingEinvoiceId}` (`Accept: application/xml`) | Get an incoming e-invoice as a XML file |
| `accept(incomingEinvoiceId)` | `POST /organizations/{id}/incoming-einvoices/{incomingEinvoiceId}/accept` | Accept an incoming e-invoice |
| `refuse(incomingEinvoiceId)` | `POST /organizations/{id}/incoming-einvoices/{incomingEinvoiceId}/refuse` | Refuse an incoming e-invoice |
| `dispute(incomingEinvoiceId)` | `POST /organizations/{id}/incoming-einvoices/{incomingEinvoiceId}/dispute` | Dispute an incoming e-invoice |
| `acceptPartially(incomingEinvoiceId)` | `POST /organizations/{id}/incoming-einvoices/{incomingEinvoiceId}/accept-partially` | Accept an incoming e-invoice in part |
| `markPaid(incomingEinvoiceId)` | `POST /organizations/{id}/incoming-einvoices/{incomingEinvoiceId}/mark-paid` | Mark an incoming e-invoice paid |

### `client.organization("organization_…").paymentsAccount`

| Method | HTTP | Summary |
|---|---|---|
| `get()` | `GET /organizations/{id}/payments-account` | Get the organization's Stripe account |
| `startOnboarding()` | `POST /organizations/{id}/payments-account/onboarding` | Start or resume the Stripe onboarding |
| `createDashboardLink()` | `POST /organizations/{id}/payments-account/dashboard-link` | Open the Stripe dashboard |
| `getOnlinePaymentSetting()` | `GET /organizations/{id}/payments-account/online-payment` | Get the online payment of invoices |
| `replaceOnlinePaymentSetting()` | `PUT /organizations/{id}/payments-account/online-payment` | Turn the online payment of invoices on or off |
| `listSepaFees()` | `GET /organizations/{id}/payments-account/sepa-fees` | List the SEPA debits' fees |
| `getSepaQuota()` | `GET /organizations/{id}/payments-account/sepa-quota` | Get the SEPA quota |

### `client.organization("organization_…").chartAccounts`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/chart-accounts` | List the chart of accounts |

### `client.organization("organization_…").chartAccountMappings`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/chart-account-mappings` | List the account mappings |

### `client.organization("organization_…").journalEntries`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/journal-entries` | List the journal entries |
| `get(journalEntryId)` | `GET /organizations/{id}/journal-entries/{journalEntryId}` | Get a journal entry |

### `client.organization("organization_…").journalLines`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/journal-lines` | List the journal lines |

### `client.organization("organization_…").fiscalYears`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/fiscal-years` | List the fiscal years |
| `get(fiscalYearId)` | `GET /organizations/{id}/fiscal-years/{fiscalYearId}` | Get a fiscal year |

### `client.organization("organization_…").reports`

| Method | HTTP | Summary |
|---|---|---|
| `getTrialBalance()` | `GET /organizations/{id}/reports/trial-balance` | Get the trial balance |
| `getGeneralLedger()` | `GET /organizations/{id}/reports/general-ledger` | Get the general ledger of an account |
| `getFinancialStatements()` | `GET /organizations/{id}/reports/financial-statements` | Get the financial statements |
| `downloadPdf()` | `GET /organizations/{id}/reports/financial-statements` (`Accept: application/pdf`) | Get the financial statements as a PDF file |
| `getVatReturn()` | `GET /organizations/{id}/reports/vat-return` | Get the VAT return |
| `getFec()` | `GET /organizations/{id}/reports/fec` (`Accept: text/plain`) | Get the FEC |
| `getLedgerIntegrity()` | `GET /organizations/{id}/reports/ledger-integrity` | Check the ledger's integrity |
| `getInvoiceAccountingExport()` | `GET /organizations/{id}/reports/invoice-accounting-export` (`Accept: text/plain`) | Export a period's invoices for an accounting software |

### `client.organization("organization_…").vatDeclarations`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/vat-declarations` | List a year's VAT declarations |
| `get(vatDeclarationId)` | `GET /organizations/{id}/vat-declarations/{vatDeclarationId}` | Get a VAT declaration |
| `getBoxSources(vatDeclarationId)` | `GET /organizations/{id}/vat-declarations/{vatDeclarationId}/box-sources` | Get the lines behind a box of a VAT declaration |

### `client.organization("organization_…").journalAttachments`

| Method | HTTP | Summary |
|---|---|---|
| `upload()` | `POST /organizations/{id}/journal-attachments` | Upload a file to the logbook |
| `delete(journalAttachmentId)` | `DELETE /organizations/{id}/journal-attachments/{journalAttachmentId}` | Cancel an upload |
| `getTranscript(journalAttachmentId)` | `GET /organizations/{id}/journal-attachments/{journalAttachmentId}/transcript` | Read the transcript of a voice note |
| `requestTranscript(journalAttachmentId)` | `POST /organizations/{id}/journal-attachments/{journalAttachmentId}/transcript` | Transcribe a voice note |
| `rotate(journalAttachmentId)` | `POST /organizations/{id}/journal-attachments/{journalAttachmentId}/rotate` | Rotate a photo of a note |

### `client.organization("organization_…").chatChannels`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/chat-channels` | List the organization's channels |
| `create()` | `POST /organizations/{id}/chat-channels` | Create a channel |

### `client.organization("organization_…").chatDocumentReferences`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/chat-document-references` | Search the documents a message may refer to |

### `client.organization("organization_…").presence`

| Method | HTTP | Summary |
|---|---|---|
| `getOrganization()` | `GET /organizations/{id}/presence` | Get who is there in an organization |
