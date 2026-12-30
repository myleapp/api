# myleapp/myle

The official PHP SDK of the [Myle API](https://developers.myleapp.fr): typed resources (readonly classes),
one exception class per error code, auto-pagination, idempotent retries, `ETag` / `If-Match`. On any PSR-18
HTTP client. Generated from the API's OpenAPI document by `sdk/generator` (Apache-2.0).

SDK version `0.5.0`, built against `Myle-API-Version: 2026-11-21`. PHP ≥ 8.2.

```sh
composer require myleapp/myle guzzlehttp/guzzle
```

Any PSR-18 client and PSR-17 factories work (Guzzle, Symfony HttpClient with nyholm/psr7…), found by
php-http/discovery or passed to the constructor.

## Quick start

```php
use Myle\Client;

$client = new Client();   // reads MYLE_API_KEY; or new Client(apiKey: '…')

$me = $client->me->get();
$org = $client->organization('organization_…');
```

### List with pagination

```php
foreach ($org->articles->list(status: 'ACTIVE') as $article) {   // follows nextCursor page after page
    echo $article->number, ' ', $article->name, "\n";
}

$page = $org->articles->list(limit: 200)->firstPage();
$page->data; $page->hasMore(); $next = $page->nextPage();
$first = $org->articles->list()->toArray(max: 1000);
```

### Create

```php
$article = $org->articles->create(number: 'A0012', name: 'Foin de prairie', vatRate: '5.5',
    unitPrice: ['amount' => '12.50', 'currency' => 'EUR']);
echo $article->id, ' ', $article->etag();
```

A create gets an `Idempotency-Key` generated once and reused by its retries: retried after a network error,
it never creates twice. Pass `idempotencyKey: 'order-2026-0042'` to choose it;
`$article->lastResponse()->idempotentReplayed` tells a replay.

### Update with If-Match

```php
$article = $org->articles->get('article_…');
$updated = $org->articles->update($article->id, name: 'Foin de luzerne', accountingNumber: null, ifMatch: $article);
```

An update is a merge patch: an argument left out is not sent (its default is `Myle\NotGiven::Value`), `null`
is sent and clears the member. `ifMatch` takes the resource you read or its etag: if someone changed it since,
the call throws `CorePreconditionFailedException` (412) and changes nothing.

### Error handling

```php
use Myle\Exception\ApiException;
use Myle\Exception\ConnectionException;
use Myle\Exception\CoreConflictException;

try {
    $org->articles->create(number: 'A0012', name: 'Foin', vatRate: '5.5');
} catch (CoreConflictException $e) {
    echo 'number taken: ', $e->context()->name;
} catch (ApiException $e) {
    echo $e->status, ' ', $e->errorCode, ' ', $e->getMessage(), ' ', $e->requestId;
} catch (ConnectionException $e) {
    echo 'no answer: ', $e->getMessage();
}
```

### Files: the invoice PDF

```php
$file = $org->invoices->downloadPdf('invoice_…');
$file->save($file->filename ?? 'invoice.pdf');   // $file->data, $file->contentType
```

An operation that also answers a file (`getInvoice` with `Accept: application/pdf`) has a method
of its own (`downloadPdf`) returning a `Myle\FileDownload`: its bytes as received (`data`),
`filename` (from `Content-Disposition`, the last path segment only), `contentType` and `lastResponse`;
`save($path)` writes the bytes. Its errors are JSON, thrown as usual.

## The client

```php
new Myle\Client(
    apiKey: '…',                       // default: MYLE_API_KEY (an organization or a user key, opaque)
    baseUrl: 'https://api.myleapp.fr', // default: MYLE_BASE_URL, else this
    maxRetries: 2,                     // network errors, 429 and 5xx (when safe to repeat)
    timeout: 60.0,                     // seconds per attempt, on the client the SDK builds
    apiVersion: '2026-11-21',          // the Myle-API-Version sent; default: this SDK's
    acceptLanguage: 'fr',              // the language of error messages; English by default
    onDeprecation: fn ($notice) => error_log($notice->operationId), // once per operation; null: silent
    httpClient: $psr18Client,          // default: Guzzle / Symfony HttpClient / php-http/discovery
);
```

Resources follow the API's paths: `$client->organization($id)->articles` is `/organizations/{id}/articles`,
`$client->me` is `/me`. A method takes the ids of its path first, then named arguments: the body's members and
the list's filters, camelCase as on the wire (`vatRate`, `updatedAfter`); `idempotencyKey` or `ifMatch` where
the operation takes them; and `options: new Myle\RequestOptions(timeout: 5.0, maxRetries: 0, headers: [...],
acceptLanguage: 'fr')`. Nested objects are arrays with camelCase keys (typed by PHPStan array shapes); a
returned model of the same shape (`Money`) is accepted in their place.

Resources come back as readonly classes: typed properties, `toArray()` for the JSON as received (unknown members
included), `get('member')`, `etag()`, `lastResponse()`. Enums are open: a property typed `BarcodeFormat|string`
holds the case when this SDK knows the value, the string otherwise (a value added to the API later); a request
takes the case or its string.

**Timeouts.** PSR-18 has none. When you pass no `httpClient`, the SDK builds Guzzle (`timeout`,
`connect_timeout`) or Symfony HttpClient (`timeout`, `max_duration`), whichever is installed, bounding each
attempt by `timeout` (`RequestOptions::$timeout` per call); otherwise it takes the client php-http/discovery
finds, with that client's own timeouts. A client you pass keeps its own configuration. A timeout is a
`Myle\Exception\TimeoutException`.

## Errors

Every error answer of the API is thrown as an `ApiException` subclass (namespace `Myle\Exception`): the class
of its error code, which extends the class of its HTTP status (`ConflictException`, `NotFoundException`…).
`errorCode` is stable, `context()` is typed by the code, `getMessage()` is the human sentence (French or English:
never parse it), `requestId` is what support asks for, `getCode()` the HTTP status. A network failure is a
`ConnectionException` (`TimeoutException` for a timeout); everything extends `MyleException`.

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
| `core.internal-error` | 500 | `CoreInternalErrorException` |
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

## Idempotency, retries, concurrency

- Operations that accept `Idempotency-Key` get one generated per call, reused by its retries.
- Retries (`maxRetries`, 2 by default): network errors and 5xx when the call is safe to repeat (`GET`, `PUT`,
  `DELETE`, or a write with an idempotency key); 429 always, after `Retry-After` (seconds or an HTTP date);
  backoff with jitter otherwise. A `Retry-After` over 60 s is not waited for: the exception carries `retryAfter`.
- Every single resource comes with its `etag()`; pass it, or the resource, as `ifMatch`.

## Versioning

Each SDK release pins the contract date it was generated against (`Myle\Version::API_VERSION`, `2026-11-21`
here) and sends it as `Myle-API-Version`: an API change never changes what this code receives. When the API
answers an operation with an older behavior (`Deprecation`, `Sunset`), `onDeprecation` is called once per
operation (an `E_USER_DEPRECATED` by default).

## Methods

### `$client->rights`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /rights` | List the rights |

### `$client->articles`

| Method | HTTP | Summary |
|---|---|---|
| `search()` | `GET /articles` | Search the articles across organizations |

### `$client->companies`

| Method | HTTP | Summary |
|---|---|---|
| `search()` | `GET /companies` | Search the companies across organizations |

### `$client->invoices`

| Method | HTTP | Summary |
|---|---|---|
| `search()` | `GET /invoices` | Search the invoices across organizations |

### `$client->quotations`

| Method | HTTP | Summary |
|---|---|---|
| `search()` | `GET /quotations` | Search the quotations across organizations |

### `$client->orders`

| Method | HTTP | Summary |
|---|---|---|
| `search()` | `GET /orders` | Search the orders across organizations |

### `$client->deliveryNotes`

| Method | HTTP | Summary |
|---|---|---|
| `search()` | `GET /delivery-notes` | Search the delivery notes across organizations |

### `$client->me`

| Method | HTTP | Summary |
|---|---|---|
| `get()` | `GET /me` | Get the signed-in user |

### `$client->me->apiKeys`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /me/api-keys` | List my API keys |
| `create()` | `POST /me/api-keys` | Create a user key |
| `get($apiKeyId)` | `GET /me/api-keys/{apiKeyId}` | Get one of my API keys |
| `revoke($apiKeyId)` | `DELETE /me/api-keys/{apiKeyId}` | Revoke one of my API keys |
| `update($apiKeyId)` | `PATCH /me/api-keys/{apiKeyId}` | Change one of my API keys |
| `rotate($apiKeyId)` | `POST /me/api-keys/{apiKeyId}/rotate` | Rotate one of my API keys |

### `$client->me->journal`

| Method | HTTP | Summary |
|---|---|---|
| `getUnreadSummary()` | `GET /me/journal/unread-summary` | Count what the caller has not read in the journals |

### `$client->me->chat`

| Method | HTTP | Summary |
|---|---|---|
| `getMeUnreadSummary()` | `GET /me/chat/unread-summary` | Count what the caller has not read in the discussions |
| `getMeInbox()` | `GET /me/chat/inbox` | Get what is waiting for the caller |

### `$client->me->chat->blockedUsers`

| Method | HTTP | Summary |
|---|---|---|
| `getMe()` | `GET /me/chat/blocked-users` | List the people the caller blocked |
| `blockChatUser($userId)` | `PUT /me/chat/blocked-users/{userId}` | Block a person |
| `unblockChatUser($userId)` | `DELETE /me/chat/blocked-users/{userId}` | Unblock a person |

### `$client->me->chatMessages`

| Method | HTTP | Summary |
|---|---|---|
| `getMe()` | `GET /me/chat-messages` | Search the messages of all the caller's channels |

### `$client->me->chatChannels`

| Method | HTTP | Summary |
|---|---|---|
| `getMe()` | `GET /me/chat-channels` | List the caller's channels |
| `getMeChatChannel($chatChannelId)` | `GET /me/chat-channels/{chatChannelId}` | Get a channel |
| `updateMe($chatChannelId)` | `PATCH /me/chat-channels/{chatChannelId}` | Edit a channel |
| `archive($chatChannelId)` | `POST /me/chat-channels/{chatChannelId}/archive` | Archive a channel |
| `unarchive($chatChannelId)` | `POST /me/chat-channels/{chatChannelId}/unarchive` | Restore an archived channel |
| `join($chatChannelId)` | `POST /me/chat-channels/{chatChannelId}/join` | Join a public channel |
| `leave($chatChannelId)` | `POST /me/chat-channels/{chatChannelId}/leave` | Leave a channel |
| `setNotificationLevel($chatChannelId)` | `PUT /me/chat-channels/{chatChannelId}/notification-level` | Set the notification level of a channel |
| `markRead($chatChannelId)` | `POST /me/chat-channels/{chatChannelId}/mark-read` | Mark a channel read |
| `signalChatTyping($chatChannelId)` | `POST /me/chat-channels/{chatChannelId}/typing` | Say the caller is typing in a channel |

### `$client->me->chatChannels->members`

| Method | HTTP | Summary |
|---|---|---|
| `add($chatChannelId, $userId)` | `PUT /me/chat-channels/{chatChannelId}/members/{userId}` | Add a member to a channel |
| `remove($chatChannelId, $userId)` | `DELETE /me/chat-channels/{chatChannelId}/members/{userId}` | Remove a member from a channel |

### `$client->me->chatChannels->readReceipts`

| Method | HTTP | Summary |
|---|---|---|
| `list($chatChannelId)` | `GET /me/chat-channels/{chatChannelId}/read-receipts` | List who has read a channel |

### `$client->me->chatChannels->activity`

| Method | HTTP | Summary |
|---|---|---|
| `list($chatChannelId)` | `GET /me/chat-channels/{chatChannelId}/activity` | Count the messages per day |

### `$client->me->chatChannels->messages`

| Method | HTTP | Summary |
|---|---|---|
| `listChat($chatChannelId)` | `GET /me/chat-channels/{chatChannelId}/messages` | List a channel's messages |
| `createChat($chatChannelId)` | `POST /me/chat-channels/{chatChannelId}/messages` | Write a message |
| `getChat($chatChannelId, $chatMessageId)` | `GET /me/chat-channels/{chatChannelId}/messages/{chatMessageId}` | Get a message |
| `deleteChat($chatChannelId, $chatMessageId)` | `DELETE /me/chat-channels/{chatChannelId}/messages/{chatMessageId}` | Delete a message |
| `updateChat($chatChannelId, $chatMessageId)` | `PATCH /me/chat-channels/{chatChannelId}/messages/{chatMessageId}` | Edit a message |
| `reportChat($chatChannelId, $chatMessageId)` | `POST /me/chat-channels/{chatChannelId}/messages/{chatMessageId}/report` | Report a message |
| `getChatLinkPreview($chatChannelId, $chatMessageId)` | `GET /me/chat-channels/{chatChannelId}/messages/{chatMessageId}/link-preview` | Get the card of a link in a message |
| `getChatThread($chatChannelId, $chatMessageId)` | `GET /me/chat-channels/{chatChannelId}/messages/{chatMessageId}/thread` | Get a thread |
| `followChatThread($chatChannelId, $chatMessageId)` | `POST /me/chat-channels/{chatChannelId}/messages/{chatMessageId}/follow-thread` | Follow a thread |
| `unfollowChatThread($chatChannelId, $chatMessageId)` | `POST /me/chat-channels/{chatChannelId}/messages/{chatMessageId}/unfollow-thread` | Stop following a thread |
| `markChatThreadRead($chatChannelId, $chatMessageId)` | `POST /me/chat-channels/{chatChannelId}/messages/{chatMessageId}/mark-thread-read` | Mark a thread read |

### `$client->me->chatChannels->messages->reactions`

| Method | HTTP | Summary |
|---|---|---|
| `addChatMessage($chatChannelId, $chatMessageId, $reactionId)` | `PUT /me/chat-channels/{chatChannelId}/messages/{chatMessageId}/reactions/{reactionId}` | React to a message |
| `removeChatMessage($chatChannelId, $chatMessageId, $reactionId)` | `DELETE /me/chat-channels/{chatChannelId}/messages/{chatMessageId}/reactions/{reactionId}` | Take back a reaction to a message |

### `$client->me->chatChannels->attachments`

| Method | HTTP | Summary |
|---|---|---|
| `uploadChat($chatChannelId)` | `POST /me/chat-channels/{chatChannelId}/attachments` | Upload a file to a channel |
| `deleteChat($chatChannelId, $chatAttachmentId)` | `DELETE /me/chat-channels/{chatChannelId}/attachments/{chatAttachmentId}` | Cancel an upload |
| `getChatTranscript($chatChannelId, $chatAttachmentId)` | `GET /me/chat-channels/{chatChannelId}/attachments/{chatAttachmentId}/transcript` | Read the transcript of a voice note |
| `requestChatTranscript($chatChannelId, $chatAttachmentId)` | `POST /me/chat-channels/{chatChannelId}/attachments/{chatAttachmentId}/transcript` | Transcribe a voice note |
| `rotateChat($chatChannelId, $chatAttachmentId)` | `POST /me/chat-channels/{chatChannelId}/attachments/{chatAttachmentId}/rotate` | Rotate a photo of a message |

### `$client->me->presence`

| Method | HTTP | Summary |
|---|---|---|
| `setMe()` | `PUT /me/presence` | Declare a device's presence |
| `getMeSettings()` | `GET /me/presence/settings` | Get the caller's presence settings |
| `updateMeSettings()` | `PATCH /me/presence/settings` | Change the caller's presence settings |

### `$client->organization('organization_…')`

| Method | HTTP | Summary |
|---|---|---|
| `get()` | `GET /organizations/{id}` | Get an organization |

### `$client->organization('organization_…')->apiKeys`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/api-keys` | List the organization's API keys |
| `create()` | `POST /organizations/{id}/api-keys` | Create an organization key |
| `get($apiKeyId)` | `GET /organizations/{id}/api-keys/{apiKeyId}` | Get one of the organization's API keys |
| `revoke($apiKeyId)` | `DELETE /organizations/{id}/api-keys/{apiKeyId}` | Revoke one of the organization's API keys |
| `update($apiKeyId)` | `PATCH /organizations/{id}/api-keys/{apiKeyId}` | Change one of the organization's API keys |
| `rotate($apiKeyId)` | `POST /organizations/{id}/api-keys/{apiKeyId}/rotate` | Rotate one of the organization's API keys |

### `$client->organization('organization_…')->articles`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/articles` | List the articles |
| `create()` | `POST /organizations/{id}/articles` | Create an article |
| `listTags()` | `GET /organizations/{id}/articles/tags` | List the articles' tags |
| `get($articleId)` | `GET /organizations/{id}/articles/{articleId}` | Get an article |
| `delete($articleId)` | `DELETE /organizations/{id}/articles/{articleId}` | Delete an article |
| `update($articleId)` | `PATCH /organizations/{id}/articles/{articleId}` | Change an article |
| `getNeighbors($articleId)` | `GET /organizations/{id}/articles/{articleId}/neighbors` | Get an article's neighbors in the list |

### `$client->organization('organization_…')->articles->barcodes`

| Method | HTTP | Summary |
|---|---|---|
| `create($articleId)` | `POST /organizations/{id}/articles/{articleId}/barcodes` | Add a barcode to an article |
| `get($articleId, $barcodeId)` | `GET /organizations/{id}/articles/{articleId}/barcodes/{barcodeId}` | Get a barcode of an article |
| `delete($articleId, $barcodeId)` | `DELETE /organizations/{id}/articles/{articleId}/barcodes/{barcodeId}` | Remove a barcode from an article |
| `update($articleId, $barcodeId)` | `PATCH /organizations/{id}/articles/{articleId}/barcodes/{barcodeId}` | Change a barcode of an article |

### `$client->organization('organization_…')->companies`

| Method | HTTP | Summary |
|---|---|---|
| `listTags()` | `GET /organizations/{id}/companies/tags` | List the companies' tags |
| `getNeighbors($companyId)` | `GET /organizations/{id}/companies/{companyId}/neighbors` | Get a company's neighbors in a list |
| `list()` | `GET /organizations/{id}/companies` | List the companies |
| `create()` | `POST /organizations/{id}/companies` | Create a company |
| `get($companyId)` | `GET /organizations/{id}/companies/{companyId}` | Get a company |
| `delete($companyId)` | `DELETE /organizations/{id}/companies/{companyId}` | Delete a company |
| `update($companyId)` | `PATCH /organizations/{id}/companies/{companyId}` | Change a company |
| `getEinvoicingRouting($companyId)` | `GET /organizations/{id}/companies/{companyId}/einvoicing-routing` | Get a customer's e-invoicing routing |
| `replaceEinvoicingRouting($companyId)` | `PUT /organizations/{id}/companies/{companyId}/einvoicing-routing` | Choose a customer's electronic address |
| `getSepaMandate($companyId)` | `GET /organizations/{id}/companies/{companyId}/sepa-mandate` | Get a customer's SEPA mandate |

### `$client->organization('organization_…')->companies->emailAddresses`

| Method | HTTP | Summary |
|---|---|---|
| `create($companyId)` | `POST /organizations/{id}/companies/{companyId}/email-addresses` | Add an e-mail address to a company |
| `delete($companyId, $companyEmailAddressId)` | `DELETE /organizations/{id}/companies/{companyId}/email-addresses/{companyEmailAddressId}` | Remove an e-mail address from a company |
| `update($companyId, $companyEmailAddressId)` | `PATCH /organizations/{id}/companies/{companyId}/email-addresses/{companyEmailAddressId}` | Change an e-mail address of a company |
| `resubscribe($companyId, $companyEmailAddressId)` | `POST /organizations/{id}/companies/{companyId}/email-addresses/{companyEmailAddressId}/resubscribe` | Subscribe an e-mail address of a company again |

### `$client->organization('organization_…')->companies->postalAddresses`

| Method | HTTP | Summary |
|---|---|---|
| `create($companyId)` | `POST /organizations/{id}/companies/{companyId}/postal-addresses` | Add a postal address to a company |
| `get($companyId, $postalAddressId)` | `GET /organizations/{id}/companies/{companyId}/postal-addresses/{postalAddressId}` | Get a postal address of a company |
| `delete($companyId, $postalAddressId)` | `DELETE /organizations/{id}/companies/{companyId}/postal-addresses/{postalAddressId}` | Remove a postal address from a company |
| `update($companyId, $postalAddressId)` | `PATCH /organizations/{id}/companies/{companyId}/postal-addresses/{postalAddressId}` | Change a postal address of a company |

### `$client->organization('organization_…')->companies->sepaMandate`

| Method | HTTP | Summary |
|---|---|---|
| `createInvitation($companyId)` | `POST /organizations/{id}/companies/{companyId}/sepa-mandate/invitation` | Invite a customer to sign a SEPA mandate |
| `revoke($companyId)` | `POST /organizations/{id}/companies/{companyId}/sepa-mandate/revoke` | Revoke a customer's SEPA mandate |

### `$client->organization('organization_…')->invoices`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/invoices` | List the invoices |
| `create()` | `POST /organizations/{id}/invoices` | Create a draft invoice |
| `listTags()` | `GET /organizations/{id}/invoices/tags` | List the invoices' tags |
| `getEligibility()` | `GET /organizations/{id}/invoices/eligibility` | Count what each batch would act on |
| `get($invoiceId)` | `GET /organizations/{id}/invoices/{invoiceId}` | Get an invoice |
| `downloadPdf($invoiceId)` | `GET /organizations/{id}/invoices/{invoiceId}` (`Accept: application/pdf`) | Get an invoice as a PDF file, as a `FileDownload` |
| `delete($invoiceId)` | `DELETE /organizations/{id}/invoices/{invoiceId}` | Delete a draft invoice |
| `update($invoiceId)` | `PATCH /organizations/{id}/invoices/{invoiceId}` | Change a draft invoice |
| `getNeighbors($invoiceId)` | `GET /organizations/{id}/invoices/{invoiceId}/neighbors` | Get an invoice's neighbors in the list |
| `validate($invoiceId)` | `POST /organizations/{id}/invoices/{invoiceId}/validate` | Validate an invoice |
| `batchValidate()` | `POST /organizations/{id}/invoices/batch-validate` | Validate several invoices |
| `batchShare()` | `POST /organizations/{id}/invoices/batch-share` | Mark several invoices as handed to their customers |
| `batchCreatePayments()` | `POST /organizations/{id}/invoices/batch-payments` | Record payments on several invoices |
| `batchCreateCreditNotes()` | `POST /organizations/{id}/invoices/batch-credit-notes` | Cancel several invoices with credit notes |
| `batchDuplicate()` | `POST /organizations/{id}/invoices/batch-duplicate` | Duplicate several invoices as drafts |
| `send($invoiceId)` | `POST /organizations/{id}/invoices/{invoiceId}/send` | Send an invoice by e-mail |
| `edit($invoiceId)` | `POST /organizations/{id}/invoices/{invoiceId}/edit` | Change a draft's lines, customer or description |
| `getEditability($invoiceId)` | `GET /organizations/{id}/invoices/{invoiceId}/editability` | Tell whether a draft can still be changed |
| `share($invoiceId)` | `POST /organizations/{id}/invoices/{invoiceId}/share` | Mark an invoice as handed to its customer |
| `markLost($invoiceId)` | `POST /organizations/{id}/invoices/{invoiceId}/mark-lost` | Write an invoice off as lost |
| `unpay($invoiceId)` | `POST /organizations/{id}/invoices/{invoiceId}/unpay` | Take an invoice back to unpaid |
| `reinvoice($invoiceId)` | `POST /organizations/{id}/invoices/{invoiceId}/reinvoice` | Re-bill a credit note as a new draft |
| `setCorrectedInvoice($invoiceId)` | `POST /organizations/{id}/invoices/{invoiceId}/set-corrected-invoice` | Name the invoice a credit note corrects |
| `getEinvoice($invoiceId)` | `GET /organizations/{id}/invoices/{invoiceId}/einvoice` | Get an invoice's e-invoice |
| `submitEinvoice($invoiceId)` | `POST /organizations/{id}/invoices/{invoiceId}/submit-einvoice` | Submit an invoice through the e-invoicing network |
| `debit($invoiceId)` | `POST /organizations/{id}/invoices/{invoiceId}/debit` | Debit an invoice by SEPA |
| `refund($invoiceId)` | `POST /organizations/{id}/invoices/{invoiceId}/refund` | Refund an invoice's Stripe payments |
| `getPaymentStatus($invoiceId)` | `GET /organizations/{id}/invoices/{invoiceId}/payment-status` | Get an invoice's payment status |

### `$client->organization('organization_…')->invoices->creditNotes`

| Method | HTTP | Summary |
|---|---|---|
| `create($invoiceId)` | `POST /organizations/{id}/invoices/{invoiceId}/credit-notes` | Cancel an invoice with a credit note |

### `$client->organization('organization_…')->invoices->correctableInvoices`

| Method | HTTP | Summary |
|---|---|---|
| `list($invoiceId)` | `GET /organizations/{id}/invoices/{invoiceId}/correctable-invoices` | List the invoices a credit note can correct |

### `$client->organization('organization_…')->invoices->statusHistory`

| Method | HTTP | Summary |
|---|---|---|
| `list($invoiceId)` | `GET /organizations/{id}/invoices/{invoiceId}/status-history` | List an invoice's status history |

### `$client->organization('organization_…')->invoices->payments`

| Method | HTTP | Summary |
|---|---|---|
| `list($invoiceId)` | `GET /organizations/{id}/invoices/{invoiceId}/payments` | List an invoice's payments |
| `create($invoiceId)` | `POST /organizations/{id}/invoices/{invoiceId}/payments` | Record a payment on an invoice |
| `get($invoiceId, $paymentId)` | `GET /organizations/{id}/invoices/{invoiceId}/payments/{paymentId}` | Get a payment of an invoice |
| `delete($invoiceId, $paymentId)` | `DELETE /organizations/{id}/invoices/{invoiceId}/payments/{paymentId}` | Remove a payment of an invoice |

### `$client->organization('organization_…')->quotations`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/quotations` | List the quotations |
| `create()` | `POST /organizations/{id}/quotations` | Create a quotation |
| `listTags()` | `GET /organizations/{id}/quotations/tags` | List the quotations' tags |
| `getEligibility()` | `GET /organizations/{id}/quotations/eligibility` | Count what each batch would act on |
| `get($quotationId)` | `GET /organizations/{id}/quotations/{quotationId}` | Get a quotation |
| `downloadPdf($quotationId)` | `GET /organizations/{id}/quotations/{quotationId}` (`Accept: application/pdf`) | Get a quotation as a PDF file, as a `FileDownload` |
| `delete($quotationId)` | `DELETE /organizations/{id}/quotations/{quotationId}` | Delete a quotation |
| `update($quotationId)` | `PATCH /organizations/{id}/quotations/{quotationId}` | Change a quotation |
| `getNeighbors($quotationId)` | `GET /organizations/{id}/quotations/{quotationId}/neighbors` | Get a quotation's neighbors in the list |
| `edit($quotationId)` | `POST /organizations/{id}/quotations/{quotationId}/edit` | Change a quotation's lines, customer or description |
| `getEditability($quotationId)` | `GET /organizations/{id}/quotations/{quotationId}/editability` | Tell whether a quotation can still be changed |
| `share($quotationId)` | `POST /organizations/{id}/quotations/{quotationId}/share` | Mark a quotation as handed to its customer |
| `approve($quotationId)` | `POST /organizations/{id}/quotations/{quotationId}/approve` | Record that the customer accepted a quotation |
| `batchShare()` | `POST /organizations/{id}/quotations/batch-share` | Mark several quotations as handed to their customers |
| `batchApprove()` | `POST /organizations/{id}/quotations/batch-approve` | Record that customers accepted several quotations |
| `batchOrder()` | `POST /organizations/{id}/quotations/batch-order` | Turn several accepted quotations into orders |
| `cancel($quotationId)` | `POST /organizations/{id}/quotations/{quotationId}/cancel` | Cancel a quotation (refused or withdrawn) |
| `extend($quotationId)` | `POST /organizations/{id}/quotations/{quotationId}/extend` | Extend a quotation's validity |
| `order($quotationId)` | `POST /organizations/{id}/quotations/{quotationId}/order` | Turn an accepted quotation into an order |
| `invoice($quotationId)` | `POST /organizations/{id}/quotations/{quotationId}/invoice` | Bill an accepted quotation |
| `send($quotationId)` | `POST /organizations/{id}/quotations/{quotationId}/send` | Send a quotation by e-mail |

### `$client->organization('organization_…')->quotations->statusHistory`

| Method | HTTP | Summary |
|---|---|---|
| `list($quotationId)` | `GET /organizations/{id}/quotations/{quotationId}/status-history` | List a quotation's status history |

### `$client->organization('organization_…')->orders`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/orders` | List the orders |
| `create()` | `POST /organizations/{id}/orders` | Create an order |
| `listTags()` | `GET /organizations/{id}/orders/tags` | List the orders' tags |
| `getEligibility()` | `GET /organizations/{id}/orders/eligibility` | Count what each batch would act on |
| `get($orderId)` | `GET /organizations/{id}/orders/{orderId}` | Get an order |
| `downloadPdf($orderId)` | `GET /organizations/{id}/orders/{orderId}` (`Accept: application/pdf`) | Get an order as a PDF file, as a `FileDownload` |
| `delete($orderId)` | `DELETE /organizations/{id}/orders/{orderId}` | Delete an order |
| `update($orderId)` | `PATCH /organizations/{id}/orders/{orderId}` | Change an order |
| `getNeighbors($orderId)` | `GET /organizations/{id}/orders/{orderId}/neighbors` | Get an order's neighbors in the list |
| `edit($orderId)` | `POST /organizations/{id}/orders/{orderId}/edit` | Change an order's lines, customer, delivery address or description |
| `getEditability($orderId)` | `GET /organizations/{id}/orders/{orderId}/editability` | Tell whether an order can still be changed |
| `share($orderId)` | `POST /organizations/{id}/orders/{orderId}/share` | Mark an order as handed to its customer |
| `approve($orderId)` | `POST /organizations/{id}/orders/{orderId}/approve` | Record that the customer confirmed an order |
| `markWaitingForDelivery($orderId)` | `POST /organizations/{id}/orders/{orderId}/mark-waiting-for-delivery` | Mark an order as prepared, waiting for its delivery |
| `cancel($orderId)` | `POST /organizations/{id}/orders/{orderId}/cancel` | Cancel an order |
| `batchShare()` | `POST /organizations/{id}/orders/batch-share` | Mark several orders as handed to their customers |
| `batchApprove()` | `POST /organizations/{id}/orders/batch-approve` | Record that customers confirmed several orders |
| `getStockAvailability($orderId)` | `GET /organizations/{id}/orders/{orderId}/stock-availability` | List the stocks an order's goods can leave from |
| `deliver($orderId)` | `POST /organizations/{id}/orders/{orderId}/deliver` | Deliver an order: make its delivery note |
| `invoice($orderId)` | `POST /organizations/{id}/orders/{orderId}/invoice` | Bill an order |
| `send($orderId)` | `POST /organizations/{id}/orders/{orderId}/send` | Send an order by e-mail |

### `$client->organization('organization_…')->orders->statusHistory`

| Method | HTTP | Summary |
|---|---|---|
| `list($orderId)` | `GET /organizations/{id}/orders/{orderId}/status-history` | List an order's status history |

### `$client->organization('organization_…')->deliveryNotes`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/delivery-notes` | List the delivery notes |
| `create()` | `POST /organizations/{id}/delivery-notes` | Create a delivery note |
| `listTags()` | `GET /organizations/{id}/delivery-notes/tags` | List the delivery notes' tags |
| `batchInvoice()` | `POST /organizations/{id}/delivery-notes/batch-invoice` | Bill several delivery notes: one invoice per customer |
| `get($deliveryNoteId)` | `GET /organizations/{id}/delivery-notes/{deliveryNoteId}` | Get a delivery note |
| `downloadPdf($deliveryNoteId)` | `GET /organizations/{id}/delivery-notes/{deliveryNoteId}` (`Accept: application/pdf`) | Get a delivery note as a PDF file, as a `FileDownload` |
| `delete($deliveryNoteId)` | `DELETE /organizations/{id}/delivery-notes/{deliveryNoteId}` | Delete a delivery note |
| `update($deliveryNoteId)` | `PATCH /organizations/{id}/delivery-notes/{deliveryNoteId}` | Change a delivery note |
| `getNeighbors($deliveryNoteId)` | `GET /organizations/{id}/delivery-notes/{deliveryNoteId}/neighbors` | Get a delivery note's neighbors in the list |
| `edit($deliveryNoteId)` | `POST /organizations/{id}/delivery-notes/{deliveryNoteId}/edit` | Change a delivery note's lines, customer, date or description |
| `getEditability($deliveryNoteId)` | `GET /organizations/{id}/delivery-notes/{deliveryNoteId}/editability` | Tell whether a delivery note can still be changed |
| `invoice($deliveryNoteId)` | `POST /organizations/{id}/delivery-notes/{deliveryNoteId}/invoice` | Bill a delivery note |
| `send($deliveryNoteId)` | `POST /organizations/{id}/delivery-notes/{deliveryNoteId}/send` | Send a delivery note by e-mail |

### `$client->organization('organization_…')->deliveryNotes->statusHistory`

| Method | HTTP | Summary |
|---|---|---|
| `list($deliveryNoteId)` | `GET /organizations/{id}/delivery-notes/{deliveryNoteId}/status-history` | List a delivery note's status history |

### `$client->organization('organization_…')->deliveryModes`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/delivery-modes` | List the delivery modes |
| `get($deliveryModeId)` | `GET /organizations/{id}/delivery-modes/{deliveryModeId}` | Get a delivery mode |

### `$client->organization('organization_…')->expenses`

| Method | HTTP | Summary |
|---|---|---|
| `listPaidWithOptions()` | `GET /organizations/{id}/expenses/paid-with-options` | List the cards an expense can be paid with |
| `list()` | `GET /organizations/{id}/expenses` | List the expenses |
| `create()` | `POST /organizations/{id}/expenses` | Create an expense |
| `import()` | `POST /organizations/{id}/expenses/import` | Make expenses from a document |
| `listSupplierSuggestions()` | `GET /organizations/{id}/expenses/supplier-suggestions` | List the supplier suggestions of the expense form |
| `get($expenseId)` | `GET /organizations/{id}/expenses/{expenseId}` | Get an expense |
| `delete($expenseId)` | `DELETE /organizations/{id}/expenses/{expenseId}` | Delete an expense |
| `update($expenseId)` | `PATCH /organizations/{id}/expenses/{expenseId}` | Correct an expense |
| `getNeighbors($expenseId)` | `GET /organizations/{id}/expenses/{expenseId}/neighbors` | Get an expense's neighbors in the list |
| `submit($expenseId)` | `POST /organizations/{id}/expenses/{expenseId}/submit` | Submit an expense for review |
| `approve($expenseId)` | `POST /organizations/{id}/expenses/{expenseId}/approve` | Approve an expense: book it to the ledger |
| `refuse($expenseId)` | `POST /organizations/{id}/expenses/{expenseId}/refuse` | Refuse an expense |
| `reextract($expenseId)` | `POST /organizations/{id}/expenses/{expenseId}/reextract` | Read an expense's document again |
| `getDocument($expenseId)` | `GET /organizations/{id}/expenses/{expenseId}/document` (`Accept: application/octet-stream`) | Download an expense's document, as a `FileDownload` |
| `rotateDocument($expenseId)` | `POST /organizations/{id}/expenses/{expenseId}/document/rotate` | Rotate the photo of a receipt |

### `$client->organization('organization_…')->expenses->claimants`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/expenses/claimants` | List the people who claim expenses |
| `get($userId)` | `GET /organizations/{id}/expenses/claimants/{userId}` | Get a claimant |
| `update($userId)` | `PATCH /organizations/{id}/expenses/claimants/{userId}` | Set a claimant up |
| `getSummary($userId)` | `GET /organizations/{id}/expenses/claimants/{userId}/summary` (`Accept: application/pdf`) | Download a person's monthly summary, as a `FileDownload` |

### `$client->organization('organization_…')->expenses->reimbursements`

| Method | HTTP | Summary |
|---|---|---|
| `preview()` | `POST /organizations/{id}/expenses/reimbursements/preview` | Preview a reimbursement |
| `list()` | `GET /organizations/{id}/expenses/reimbursements` | List the reimbursements |
| `create()` | `POST /organizations/{id}/expenses/reimbursements` | Reimburse expenses |
| `get($expenseReimbursementId)` | `GET /organizations/{id}/expenses/reimbursements/{expenseReimbursementId}` | Get a reimbursement |
| `cancel($expenseReimbursementId)` | `POST /organizations/{id}/expenses/reimbursements/{expenseReimbursementId}/cancel` | Cancel a reimbursement |

### `$client->organization('organization_…')->mileage`

| Method | HTTP | Summary |
|---|---|---|
| `getSummary()` | `GET /organizations/{id}/mileage/summary` | Get a person's year of allowances |
| `createClaim()` | `POST /organizations/{id}/mileage/claims` | Claim a month's allowance |
| `createRegularization()` | `POST /organizations/{id}/mileage/regularizations` | Regularize a year's allowances |

### `$client->organization('organization_…')->mileage->vehicles`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/mileage/vehicles` | List the vehicles |
| `create()` | `POST /organizations/{id}/mileage/vehicles` | Register a vehicle |
| `get($mileageVehicleId)` | `GET /organizations/{id}/mileage/vehicles/{mileageVehicleId}` | Get a vehicle |
| `update($mileageVehicleId)` | `PATCH /organizations/{id}/mileage/vehicles/{mileageVehicleId}` | Change a vehicle |

### `$client->organization('organization_…')->mileage->trips`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/mileage/trips` | List the trips |
| `create()` | `POST /organizations/{id}/mileage/trips` | Record a trip |
| `get($mileageTripId)` | `GET /organizations/{id}/mileage/trips/{mileageTripId}` | Get a trip |
| `delete($mileageTripId)` | `DELETE /organizations/{id}/mileage/trips/{mileageTripId}` | Delete a trip |
| `update($mileageTripId)` | `PATCH /organizations/{id}/mileage/trips/{mileageTripId}` | Correct a trip |

### `$client->organization('organization_…')->inboundMail`

| Method | HTTP | Summary |
|---|---|---|
| `get()` | `GET /organizations/{id}/inbound-mail` | Get the deposit mailbox |
| `regenerateAddress()` | `POST /organizations/{id}/inbound-mail/regenerate` | Make or replace the deposit address |
| `listMessages()` | `GET /organizations/{id}/inbound-mail/messages` | List the messages received |

### `$client->organization('organization_…')->inboundMail->senders`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/inbound-mail/senders` | List the trusted senders |
| `create()` | `POST /organizations/{id}/inbound-mail/senders` | Trust a sender |
| `delete($inboundMailSenderId)` | `DELETE /organizations/{id}/inbound-mail/senders/{inboundMailSenderId}` | Forget a sender |

### `$client->organization('organization_…')->journalNotes`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/journal-notes` | List the journal's notes |
| `create()` | `POST /organizations/{id}/journal-notes` | File a note in the journal |
| `listPinned()` | `GET /organizations/{id}/journal-notes/pinned` | List the pinned notes |
| `listTags()` | `GET /organizations/{id}/journal-notes/tags` | List the journal's tags |
| `listActivity()` | `GET /organizations/{id}/journal-notes/activity` | Count the notes per day |
| `listJournalReadReceipts()` | `GET /organizations/{id}/journal-notes/read-receipts` | List who has read the journal |
| `markJournalRead()` | `POST /organizations/{id}/journal-notes/mark-read` | Mark the journal read |
| `get($journalNoteId)` | `GET /organizations/{id}/journal-notes/{journalNoteId}` | Get a journal note |
| `delete($journalNoteId)` | `DELETE /organizations/{id}/journal-notes/{journalNoteId}` | Delete a journal note |
| `update($journalNoteId)` | `PATCH /organizations/{id}/journal-notes/{journalNoteId}` | Edit a journal note |
| `pin($journalNoteId)` | `POST /organizations/{id}/journal-notes/{journalNoteId}/pin` | Pin a journal note |
| `unpin($journalNoteId)` | `POST /organizations/{id}/journal-notes/{journalNoteId}/unpin` | Unpin a journal note |

### `$client->organization('organization_…')->journalNotes->revisions`

| Method | HTTP | Summary |
|---|---|---|
| `list($journalNoteId)` | `GET /organizations/{id}/journal-notes/{journalNoteId}/revisions` | List a journal note's prior versions |

### `$client->organization('organization_…')->journalNotes->reactions`

| Method | HTTP | Summary |
|---|---|---|
| `add($journalNoteId, $reactionId)` | `PUT /organizations/{id}/journal-notes/{journalNoteId}/reactions/{reactionId}` | React to a journal note |
| `remove($journalNoteId, $reactionId)` | `DELETE /organizations/{id}/journal-notes/{journalNoteId}/reactions/{reactionId}` | Take back a reaction to a journal note |

### `$client->organization('organization_…')->einvoicing`

| Method | HTTP | Summary |
|---|---|---|
| `get()` | `GET /organizations/{id}/einvoicing` | Get the organization's e-invoicing |
| `connect()` | `POST /organizations/{id}/einvoicing/connect` | Start connecting the organization to SuperPDP |
| `disconnect()` | `POST /organizations/{id}/einvoicing/disconnect` | Disconnect the organization from SuperPDP |
| `sync()` | `POST /organizations/{id}/einvoicing/sync` | Read the verification statuses from SuperPDP |
| `getAddress()` | `GET /organizations/{id}/einvoicing/address` | Get the organization's electronic address |
| `replaceAddress()` | `PUT /organizations/{id}/einvoicing/address` | Choose the organization's electronic address |

### `$client->organization('organization_…')->einvoices`

| Method | HTTP | Summary |
|---|---|---|
| `listOutgoingFailures()` | `GET /organizations/{id}/einvoices/outgoing-failures` | List the failed submissions |

### `$client->organization('organization_…')->incomingEinvoices`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/incoming-einvoices` | List the incoming e-invoices |
| `get($incomingEinvoiceId)` | `GET /organizations/{id}/incoming-einvoices/{incomingEinvoiceId}` | Get an incoming e-invoice |
| `downloadPdf($incomingEinvoiceId)` | `GET /organizations/{id}/incoming-einvoices/{incomingEinvoiceId}` (`Accept: application/pdf`) | Get an incoming e-invoice as a PDF file, as a `FileDownload` |
| `downloadXml($incomingEinvoiceId)` | `GET /organizations/{id}/incoming-einvoices/{incomingEinvoiceId}` (`Accept: application/xml`) | Get an incoming e-invoice as a XML file, as a `FileDownload` |
| `accept($incomingEinvoiceId)` | `POST /organizations/{id}/incoming-einvoices/{incomingEinvoiceId}/accept` | Accept an incoming e-invoice |
| `refuse($incomingEinvoiceId)` | `POST /organizations/{id}/incoming-einvoices/{incomingEinvoiceId}/refuse` | Refuse an incoming e-invoice |
| `dispute($incomingEinvoiceId)` | `POST /organizations/{id}/incoming-einvoices/{incomingEinvoiceId}/dispute` | Dispute an incoming e-invoice |
| `acceptPartially($incomingEinvoiceId)` | `POST /organizations/{id}/incoming-einvoices/{incomingEinvoiceId}/accept-partially` | Accept an incoming e-invoice in part |
| `markPaid($incomingEinvoiceId)` | `POST /organizations/{id}/incoming-einvoices/{incomingEinvoiceId}/mark-paid` | Mark an incoming e-invoice paid |

### `$client->organization('organization_…')->paymentsAccount`

| Method | HTTP | Summary |
|---|---|---|
| `get()` | `GET /organizations/{id}/payments-account` | Get the organization's Stripe account |
| `startOnboarding()` | `POST /organizations/{id}/payments-account/onboarding` | Start or resume the Stripe onboarding |
| `createDashboardLink()` | `POST /organizations/{id}/payments-account/dashboard-link` | Open the Stripe dashboard |
| `getOnlinePaymentSetting()` | `GET /organizations/{id}/payments-account/online-payment` | Get the online payment of invoices |
| `replaceOnlinePaymentSetting()` | `PUT /organizations/{id}/payments-account/online-payment` | Turn the online payment of invoices on or off |
| `listSepaFees()` | `GET /organizations/{id}/payments-account/sepa-fees` | List the SEPA debits' fees |
| `getSepaQuota()` | `GET /organizations/{id}/payments-account/sepa-quota` | Get the SEPA quota |

### `$client->organization('organization_…')->chartAccounts`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/chart-accounts` | List the chart of accounts |

### `$client->organization('organization_…')->chartAccountMappings`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/chart-account-mappings` | List the account mappings |

### `$client->organization('organization_…')->journalEntries`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/journal-entries` | List the journal entries |
| `get($journalEntryId)` | `GET /organizations/{id}/journal-entries/{journalEntryId}` | Get a journal entry |

### `$client->organization('organization_…')->journalLines`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/journal-lines` | List the journal lines |

### `$client->organization('organization_…')->fiscalYears`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/fiscal-years` | List the fiscal years |
| `get($fiscalYearId)` | `GET /organizations/{id}/fiscal-years/{fiscalYearId}` | Get a fiscal year |

### `$client->organization('organization_…')->reports`

| Method | HTTP | Summary |
|---|---|---|
| `getTrialBalance()` | `GET /organizations/{id}/reports/trial-balance` | Get the trial balance |
| `getGeneralLedger()` | `GET /organizations/{id}/reports/general-ledger` | Get the general ledger of an account |
| `getFinancialStatements()` | `GET /organizations/{id}/reports/financial-statements` | Get the financial statements |
| `downloadPdf()` | `GET /organizations/{id}/reports/financial-statements` (`Accept: application/pdf`) | Get the financial statements as a PDF file, as a `FileDownload` |
| `getVatReturn()` | `GET /organizations/{id}/reports/vat-return` | Get the VAT return |
| `getFec()` | `GET /organizations/{id}/reports/fec` (`Accept: text/plain`) | Get the FEC, as a `FileDownload` |
| `getLedgerIntegrity()` | `GET /organizations/{id}/reports/ledger-integrity` | Check the ledger's integrity |
| `getInvoiceAccountingExport()` | `GET /organizations/{id}/reports/invoice-accounting-export` (`Accept: text/plain`) | Export a period's invoices for an accounting software, as a `FileDownload` |

### `$client->organization('organization_…')->vatDeclarations`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/vat-declarations` | List a year's VAT declarations |
| `get($vatDeclarationId)` | `GET /organizations/{id}/vat-declarations/{vatDeclarationId}` | Get a VAT declaration |
| `getBoxSources($vatDeclarationId)` | `GET /organizations/{id}/vat-declarations/{vatDeclarationId}/box-sources` | Get the lines behind a box of a VAT declaration |

### `$client->organization('organization_…')->journalAttachments`

| Method | HTTP | Summary |
|---|---|---|
| `upload()` | `POST /organizations/{id}/journal-attachments` | Upload a file to the logbook |
| `delete($journalAttachmentId)` | `DELETE /organizations/{id}/journal-attachments/{journalAttachmentId}` | Cancel an upload |
| `getTranscript($journalAttachmentId)` | `GET /organizations/{id}/journal-attachments/{journalAttachmentId}/transcript` | Read the transcript of a voice note |
| `requestTranscript($journalAttachmentId)` | `POST /organizations/{id}/journal-attachments/{journalAttachmentId}/transcript` | Transcribe a voice note |
| `rotate($journalAttachmentId)` | `POST /organizations/{id}/journal-attachments/{journalAttachmentId}/rotate` | Rotate a photo of a note |

### `$client->organization('organization_…')->chatChannels`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/chat-channels` | List the organization's channels |
| `create()` | `POST /organizations/{id}/chat-channels` | Create a channel |

### `$client->organization('organization_…')->chatDocumentReferences`

| Method | HTTP | Summary |
|---|---|---|
| `list()` | `GET /organizations/{id}/chat-document-references` | Search the documents a message may refer to |

### `$client->organization('organization_…')->presence`

| Method | HTTP | Summary |
|---|---|---|
| `getOrganization()` | `GET /organizations/{id}/presence` | Get who is there in an organization |
