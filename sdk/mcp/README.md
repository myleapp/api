# @myleapp/myle-mcp

The MCP server of the [Myle API](https://developers.myleapp.fr): one tool per operation of the API, for
Claude and any other MCP client. It runs on the official TypeScript SDK (`@myleapp/myle`), authenticates
with a Myle API key, and is **read-only by default**: the tools that create or change something are
offered only with `--allow-writes`, and deletions are marked destructive (`destructiveHint`), so a client
asks before running them.

Built against `Myle-API-Version: 2026-11-21`.

## Claude Code

```sh
claude mcp add myle --env MYLE_API_KEY=<your key> -- npx -y @myleapp/myle-mcp
# with writes:
claude mcp add myle --env MYLE_API_KEY=<your key> -- npx -y @myleapp/myle-mcp --allow-writes
```

Or in a project's `.mcp.json`, the key taken from your environment:

```json
{
  "mcpServers": {
    "myle": {
      "command": "npx",
      "args": ["-y", "@myleapp/myle-mcp"],
      "env": { "MYLE_API_KEY": "${MYLE_API_KEY}" }
    }
  }
}
```

## Claude Desktop

In `claude_desktop_config.json` (Settings → Developer → Edit Config):

```json
{
  "mcpServers": {
    "myle": {
      "command": "npx",
      "args": ["-y", "@myleapp/myle-mcp"],
      "env": { "MYLE_API_KEY": "<your key>" }
    }
  }
}
```

Add `"--allow-writes"` to `args` to let Claude create and change data. Restart Claude Desktop after editing.

## The key

Use an **organization key** (it acts as its own robot account, with the rights configured on it) and give
it only the rights the assistant needs: a key with list rights only cannot write, whatever the server allows.
A user key works too (it acts as you). Keys are created in Myle, « Clés d'API ». The operations that manage
keys accept a signed-in session only, so they have no tool here.

Environment: `MYLE_API_KEY` (required), `MYLE_BASE_URL` (another API address), `MYLE_API_VERSION` (another
contract date), `MYLE_ACCEPT_LANGUAGE` (`fr` or `en`: the language of error sentences).

## Tools

Each tool answers JSON: `{etag, data}` for one resource, `{data, nextCursor}` for a page of a list (pass
`nextCursor` as `cursor` for the next), `{done: true}` for a deletion. An error answers
`{code, error, context, status, requestId}`.

| Tool | Writes | Operation |
|---|---|---|
| `get_me` |  | `GET /me`: Get the signed-in user |
| `get_organization` |  | `GET /organizations/{id}`: Get an organization |
| `list_rights` |  | `GET /rights`: List the rights |
| `list_articles` |  | `GET /organizations/{id}/articles`: List the articles |
| `create_article` | yes | `POST /organizations/{id}/articles`: Create an article |
| `list_article_tags` |  | `GET /organizations/{id}/articles/tags`: List the articles' tags |
| `get_article` |  | `GET /organizations/{id}/articles/{articleId}`: Get an article |
| `delete_article` | deletes | `DELETE /organizations/{id}/articles/{articleId}`: Delete an article |
| `update_article` | yes | `PATCH /organizations/{id}/articles/{articleId}`: Change an article |
| `get_article_neighbors` |  | `GET /organizations/{id}/articles/{articleId}/neighbors`: Get an article's neighbors in the list |
| `create_article_barcode` | yes | `POST /organizations/{id}/articles/{articleId}/barcodes`: Add a barcode to an article |
| `get_article_barcode` |  | `GET /organizations/{id}/articles/{articleId}/barcodes/{barcodeId}`: Get a barcode of an article |
| `delete_article_barcode` | deletes | `DELETE /organizations/{id}/articles/{articleId}/barcodes/{barcodeId}`: Remove a barcode from an article |
| `update_article_barcode` | yes | `PATCH /organizations/{id}/articles/{articleId}/barcodes/{barcodeId}`: Change a barcode of an article |
| `search_articles` |  | `GET /articles`: Search the articles across organizations |
| `list_company_tags` |  | `GET /organizations/{id}/companies/tags`: List the companies' tags |
| `get_company_neighbors` |  | `GET /organizations/{id}/companies/{companyId}/neighbors`: Get a company's neighbors in a list |
| `create_company_email_address` | yes | `POST /organizations/{id}/companies/{companyId}/email-addresses`: Add an e-mail address to a company |
| `delete_company_email_address` | deletes | `DELETE /organizations/{id}/companies/{companyId}/email-addresses/{companyEmailAddressId}`: Remove an e-mail address from a company |
| `update_company_email_address` | yes | `PATCH /organizations/{id}/companies/{companyId}/email-addresses/{companyEmailAddressId}`: Change an e-mail address of a company |
| `resubscribe_company_email_address` | yes | `POST /organizations/{id}/companies/{companyId}/email-addresses/{companyEmailAddressId}/resubscribe`: Subscribe an e-mail address of a company again |
| `create_company_postal_address` | yes | `POST /organizations/{id}/companies/{companyId}/postal-addresses`: Add a postal address to a company |
| `get_company_postal_address` |  | `GET /organizations/{id}/companies/{companyId}/postal-addresses/{postalAddressId}`: Get a postal address of a company |
| `delete_company_postal_address` | deletes | `DELETE /organizations/{id}/companies/{companyId}/postal-addresses/{postalAddressId}`: Remove a postal address from a company |
| `update_company_postal_address` | yes | `PATCH /organizations/{id}/companies/{companyId}/postal-addresses/{postalAddressId}`: Change a postal address of a company |
| `list_companies` |  | `GET /organizations/{id}/companies`: List the companies |
| `create_company` | yes | `POST /organizations/{id}/companies`: Create a company |
| `get_company` |  | `GET /organizations/{id}/companies/{companyId}`: Get a company |
| `delete_company` | deletes | `DELETE /organizations/{id}/companies/{companyId}`: Delete a company |
| `update_company` | yes | `PATCH /organizations/{id}/companies/{companyId}`: Change a company |
| `search_companies` |  | `GET /companies`: Search the companies across organizations |
| `list_invoices` |  | `GET /organizations/{id}/invoices`: List the invoices |
| `create_invoice` | yes | `POST /organizations/{id}/invoices`: Create a draft invoice |
| `list_invoice_tags` |  | `GET /organizations/{id}/invoices/tags`: List the invoices' tags |
| `get_invoice_eligibility` |  | `GET /organizations/{id}/invoices/eligibility`: Count what each batch would act on |
| `get_invoice` |  | `GET /organizations/{id}/invoices/{invoiceId}`: Get an invoice |
| `delete_invoice` | deletes | `DELETE /organizations/{id}/invoices/{invoiceId}`: Delete a draft invoice |
| `update_invoice` | yes | `PATCH /organizations/{id}/invoices/{invoiceId}`: Change a draft invoice |
| `get_invoice_neighbors` |  | `GET /organizations/{id}/invoices/{invoiceId}/neighbors`: Get an invoice's neighbors in the list |
| `validate_invoice` | yes | `POST /organizations/{id}/invoices/{invoiceId}/validate`: Validate an invoice |
| `batch_validate_invoices` | yes | `POST /organizations/{id}/invoices/batch-validate`: Validate several invoices |
| `batch_share_invoices` | yes | `POST /organizations/{id}/invoices/batch-share`: Mark several invoices as handed to their customers |
| `batch_create_invoice_payments` | yes | `POST /organizations/{id}/invoices/batch-payments`: Record payments on several invoices |
| `batch_create_invoice_credit_notes` | yes | `POST /organizations/{id}/invoices/batch-credit-notes`: Cancel several invoices with credit notes |
| `batch_duplicate_invoices` | yes | `POST /organizations/{id}/invoices/batch-duplicate`: Duplicate several invoices as drafts |
| `send_invoice` | yes | `POST /organizations/{id}/invoices/{invoiceId}/send`: Send an invoice by e-mail |
| `create_invoice_credit_note` | yes | `POST /organizations/{id}/invoices/{invoiceId}/credit-notes`: Cancel an invoice with a credit note |
| `edit_invoice` | yes | `POST /organizations/{id}/invoices/{invoiceId}/edit`: Change a draft's lines, customer or description |
| `get_invoice_editability` |  | `GET /organizations/{id}/invoices/{invoiceId}/editability`: Tell whether a draft can still be changed |
| `share_invoice` | yes | `POST /organizations/{id}/invoices/{invoiceId}/share`: Mark an invoice as handed to its customer |
| `mark_invoice_lost` | yes | `POST /organizations/{id}/invoices/{invoiceId}/mark-lost`: Write an invoice off as lost |
| `unpay_invoice` | yes | `POST /organizations/{id}/invoices/{invoiceId}/unpay`: Take an invoice back to unpaid |
| `reinvoice_invoice` | yes | `POST /organizations/{id}/invoices/{invoiceId}/reinvoice`: Re-bill a credit note as a new draft |
| `list_invoice_correctable_invoices` |  | `GET /organizations/{id}/invoices/{invoiceId}/correctable-invoices`: List the invoices a credit note can correct |
| `set_invoice_corrected_invoice` | yes | `POST /organizations/{id}/invoices/{invoiceId}/set-corrected-invoice`: Name the invoice a credit note corrects |
| `list_invoice_status_history` |  | `GET /organizations/{id}/invoices/{invoiceId}/status-history`: List an invoice's status history |
| `list_invoice_payments` |  | `GET /organizations/{id}/invoices/{invoiceId}/payments`: List an invoice's payments |
| `create_invoice_payment` | yes | `POST /organizations/{id}/invoices/{invoiceId}/payments`: Record a payment on an invoice |
| `get_invoice_payment` |  | `GET /organizations/{id}/invoices/{invoiceId}/payments/{paymentId}`: Get a payment of an invoice |
| `delete_invoice_payment` | deletes | `DELETE /organizations/{id}/invoices/{invoiceId}/payments/{paymentId}`: Remove a payment of an invoice |
| `search_invoices` |  | `GET /invoices`: Search the invoices across organizations |
| `list_quotations` |  | `GET /organizations/{id}/quotations`: List the quotations |
| `create_quotation` | yes | `POST /organizations/{id}/quotations`: Create a quotation |
| `list_quotation_tags` |  | `GET /organizations/{id}/quotations/tags`: List the quotations' tags |
| `get_quotation_eligibility` |  | `GET /organizations/{id}/quotations/eligibility`: Count what each batch would act on |
| `get_quotation` |  | `GET /organizations/{id}/quotations/{quotationId}`: Get a quotation |
| `delete_quotation` | deletes | `DELETE /organizations/{id}/quotations/{quotationId}`: Delete a quotation |
| `update_quotation` | yes | `PATCH /organizations/{id}/quotations/{quotationId}`: Change a quotation |
| `get_quotation_neighbors` |  | `GET /organizations/{id}/quotations/{quotationId}/neighbors`: Get a quotation's neighbors in the list |
| `edit_quotation` | yes | `POST /organizations/{id}/quotations/{quotationId}/edit`: Change a quotation's lines, customer or description |
| `get_quotation_editability` |  | `GET /organizations/{id}/quotations/{quotationId}/editability`: Tell whether a quotation can still be changed |
| `share_quotation` | yes | `POST /organizations/{id}/quotations/{quotationId}/share`: Mark a quotation as handed to its customer |
| `approve_quotation` | yes | `POST /organizations/{id}/quotations/{quotationId}/approve`: Record that the customer accepted a quotation |
| `batch_share_quotations` | yes | `POST /organizations/{id}/quotations/batch-share`: Mark several quotations as handed to their customers |
| `batch_approve_quotations` | yes | `POST /organizations/{id}/quotations/batch-approve`: Record that customers accepted several quotations |
| `batch_order_quotations` | yes | `POST /organizations/{id}/quotations/batch-order`: Turn several accepted quotations into orders |
| `cancel_quotation` | yes | `POST /organizations/{id}/quotations/{quotationId}/cancel`: Cancel a quotation (refused or withdrawn) |
| `extend_quotation` | yes | `POST /organizations/{id}/quotations/{quotationId}/extend`: Extend a quotation's validity |
| `order_quotation` | yes | `POST /organizations/{id}/quotations/{quotationId}/order`: Turn an accepted quotation into an order |
| `invoice_quotation` | yes | `POST /organizations/{id}/quotations/{quotationId}/invoice`: Bill an accepted quotation |
| `send_quotation` | yes | `POST /organizations/{id}/quotations/{quotationId}/send`: Send a quotation by e-mail |
| `list_quotation_status_history` |  | `GET /organizations/{id}/quotations/{quotationId}/status-history`: List a quotation's status history |
| `search_quotations` |  | `GET /quotations`: Search the quotations across organizations |
| `list_orders` |  | `GET /organizations/{id}/orders`: List the orders |
| `create_order` | yes | `POST /organizations/{id}/orders`: Create an order |
| `list_order_tags` |  | `GET /organizations/{id}/orders/tags`: List the orders' tags |
| `get_order_eligibility` |  | `GET /organizations/{id}/orders/eligibility`: Count what each batch would act on |
| `get_order` |  | `GET /organizations/{id}/orders/{orderId}`: Get an order |
| `delete_order` | deletes | `DELETE /organizations/{id}/orders/{orderId}`: Delete an order |
| `update_order` | yes | `PATCH /organizations/{id}/orders/{orderId}`: Change an order |
| `get_order_neighbors` |  | `GET /organizations/{id}/orders/{orderId}/neighbors`: Get an order's neighbors in the list |
| `edit_order` | yes | `POST /organizations/{id}/orders/{orderId}/edit`: Change an order's lines, customer, delivery address or description |
| `get_order_editability` |  | `GET /organizations/{id}/orders/{orderId}/editability`: Tell whether an order can still be changed |
| `share_order` | yes | `POST /organizations/{id}/orders/{orderId}/share`: Mark an order as handed to its customer |
| `approve_order` | yes | `POST /organizations/{id}/orders/{orderId}/approve`: Record that the customer confirmed an order |
| `mark_order_waiting_for_delivery` | yes | `POST /organizations/{id}/orders/{orderId}/mark-waiting-for-delivery`: Mark an order as prepared, waiting for its delivery |
| `cancel_order` | yes | `POST /organizations/{id}/orders/{orderId}/cancel`: Cancel an order |
| `batch_share_orders` | yes | `POST /organizations/{id}/orders/batch-share`: Mark several orders as handed to their customers |
| `batch_approve_orders` | yes | `POST /organizations/{id}/orders/batch-approve`: Record that customers confirmed several orders |
| `get_order_stock_availability` |  | `GET /organizations/{id}/orders/{orderId}/stock-availability`: List the stocks an order's goods can leave from |
| `deliver_order` | yes | `POST /organizations/{id}/orders/{orderId}/deliver`: Deliver an order: make its delivery note |
| `invoice_order` | yes | `POST /organizations/{id}/orders/{orderId}/invoice`: Bill an order |
| `send_order` | yes | `POST /organizations/{id}/orders/{orderId}/send`: Send an order by e-mail |
| `list_order_status_history` |  | `GET /organizations/{id}/orders/{orderId}/status-history`: List an order's status history |
| `search_orders` |  | `GET /orders`: Search the orders across organizations |
| `list_delivery_notes` |  | `GET /organizations/{id}/delivery-notes`: List the delivery notes |
| `create_delivery_note` | yes | `POST /organizations/{id}/delivery-notes`: Create a delivery note |
| `list_delivery_note_tags` |  | `GET /organizations/{id}/delivery-notes/tags`: List the delivery notes' tags |
| `batch_invoice_delivery_notes` | yes | `POST /organizations/{id}/delivery-notes/batch-invoice`: Bill several delivery notes: one invoice per customer |
| `get_delivery_note` |  | `GET /organizations/{id}/delivery-notes/{deliveryNoteId}`: Get a delivery note |
| `delete_delivery_note` | deletes | `DELETE /organizations/{id}/delivery-notes/{deliveryNoteId}`: Delete a delivery note |
| `update_delivery_note` | yes | `PATCH /organizations/{id}/delivery-notes/{deliveryNoteId}`: Change a delivery note |
| `get_delivery_note_neighbors` |  | `GET /organizations/{id}/delivery-notes/{deliveryNoteId}/neighbors`: Get a delivery note's neighbors in the list |
| `edit_delivery_note` | yes | `POST /organizations/{id}/delivery-notes/{deliveryNoteId}/edit`: Change a delivery note's lines, customer, date or description |
| `get_delivery_note_editability` |  | `GET /organizations/{id}/delivery-notes/{deliveryNoteId}/editability`: Tell whether a delivery note can still be changed |
| `invoice_delivery_note` | yes | `POST /organizations/{id}/delivery-notes/{deliveryNoteId}/invoice`: Bill a delivery note |
| `send_delivery_note` | yes | `POST /organizations/{id}/delivery-notes/{deliveryNoteId}/send`: Send a delivery note by e-mail |
| `list_delivery_note_status_history` |  | `GET /organizations/{id}/delivery-notes/{deliveryNoteId}/status-history`: List a delivery note's status history |
| `search_delivery_notes` |  | `GET /delivery-notes`: Search the delivery notes across organizations |
| `list_delivery_modes` |  | `GET /organizations/{id}/delivery-modes`: List the delivery modes |
| `get_delivery_mode` |  | `GET /organizations/{id}/delivery-modes/{deliveryModeId}`: Get a delivery mode |
| `list_expense_paid_with_options` |  | `GET /organizations/{id}/expenses/paid-with-options`: List the cards an expense can be paid with |
| `list_expense_claimants` |  | `GET /organizations/{id}/expenses/claimants`: List the people who claim expenses |
| `get_expense_claimant` |  | `GET /organizations/{id}/expenses/claimants/{userId}`: Get a claimant |
| `update_expense_claimant` | yes | `PATCH /organizations/{id}/expenses/claimants/{userId}`: Set a claimant up |
| `preview_expense_reimbursements` | yes | `POST /organizations/{id}/expenses/reimbursements/preview`: Preview a reimbursement |
| `list_expense_reimbursements` |  | `GET /organizations/{id}/expenses/reimbursements`: List the reimbursements |
| `create_expense_reimbursements` | yes | `POST /organizations/{id}/expenses/reimbursements`: Reimburse expenses |
| `get_expense_reimbursement` |  | `GET /organizations/{id}/expenses/reimbursements/{expenseReimbursementId}`: Get a reimbursement |
| `cancel_expense_reimbursement` | yes | `POST /organizations/{id}/expenses/reimbursements/{expenseReimbursementId}/cancel`: Cancel a reimbursement |
| `list_expenses` |  | `GET /organizations/{id}/expenses`: List the expenses |
| `create_expense` | yes | `POST /organizations/{id}/expenses`: Create an expense |
| `list_expense_supplier_suggestions` |  | `GET /organizations/{id}/expenses/supplier-suggestions`: List the supplier suggestions of the expense form |
| `get_expense` |  | `GET /organizations/{id}/expenses/{expenseId}`: Get an expense |
| `delete_expense` | deletes | `DELETE /organizations/{id}/expenses/{expenseId}`: Delete an expense |
| `update_expense` | yes | `PATCH /organizations/{id}/expenses/{expenseId}`: Correct an expense |
| `get_expense_neighbors` |  | `GET /organizations/{id}/expenses/{expenseId}/neighbors`: Get an expense's neighbors in the list |
| `submit_expense` | yes | `POST /organizations/{id}/expenses/{expenseId}/submit`: Submit an expense for review |
| `approve_expense` | yes | `POST /organizations/{id}/expenses/{expenseId}/approve`: Approve an expense: book it to the ledger |
| `refuse_expense` | yes | `POST /organizations/{id}/expenses/{expenseId}/refuse`: Refuse an expense |
| `reextract_expense` | yes | `POST /organizations/{id}/expenses/{expenseId}/reextract`: Read an expense's document again |
| `rotate_expense_document` | yes | `POST /organizations/{id}/expenses/{expenseId}/document/rotate`: Rotate the photo of a receipt |
| `list_mileage_vehicles` |  | `GET /organizations/{id}/mileage/vehicles`: List the vehicles |
| `create_mileage_vehicle` | yes | `POST /organizations/{id}/mileage/vehicles`: Register a vehicle |
| `get_mileage_vehicle` |  | `GET /organizations/{id}/mileage/vehicles/{mileageVehicleId}`: Get a vehicle |
| `update_mileage_vehicle` | yes | `PATCH /organizations/{id}/mileage/vehicles/{mileageVehicleId}`: Change a vehicle |
| `list_mileage_trips` |  | `GET /organizations/{id}/mileage/trips`: List the trips |
| `create_mileage_trip` | yes | `POST /organizations/{id}/mileage/trips`: Record a trip |
| `get_mileage_trip` |  | `GET /organizations/{id}/mileage/trips/{mileageTripId}`: Get a trip |
| `delete_mileage_trip` | deletes | `DELETE /organizations/{id}/mileage/trips/{mileageTripId}`: Delete a trip |
| `update_mileage_trip` | yes | `PATCH /organizations/{id}/mileage/trips/{mileageTripId}`: Correct a trip |
| `get_mileage_summary` |  | `GET /organizations/{id}/mileage/summary`: Get a person's year of allowances |
| `create_mileage_claim` | yes | `POST /organizations/{id}/mileage/claims`: Claim a month's allowance |
| `create_mileage_regularization` | yes | `POST /organizations/{id}/mileage/regularizations`: Regularize a year's allowances |
| `get_inbound_mail` |  | `GET /organizations/{id}/inbound-mail`: Get the deposit mailbox |
| `regenerate_inbound_mail_address` | yes | `POST /organizations/{id}/inbound-mail/regenerate`: Make or replace the deposit address |
| `list_inbound_mail_messages` |  | `GET /organizations/{id}/inbound-mail/messages`: List the messages received |
| `list_inbound_mail_senders` |  | `GET /organizations/{id}/inbound-mail/senders`: List the trusted senders |
| `create_inbound_mail_sender` | yes | `POST /organizations/{id}/inbound-mail/senders`: Trust a sender |
| `delete_inbound_mail_sender` | deletes | `DELETE /organizations/{id}/inbound-mail/senders/{inboundMailSenderId}`: Forget a sender |
| `list_journal_notes` |  | `GET /organizations/{id}/journal-notes`: List the journal's notes |
| `create_journal_note` | yes | `POST /organizations/{id}/journal-notes`: File a note in the journal |
| `list_pinned_journal_notes` |  | `GET /organizations/{id}/journal-notes/pinned`: List the pinned notes |
| `list_journal_note_tags` |  | `GET /organizations/{id}/journal-notes/tags`: List the journal's tags |
| `list_journal_note_activity` |  | `GET /organizations/{id}/journal-notes/activity`: Count the notes per day |
| `list_journal_read_receipts` |  | `GET /organizations/{id}/journal-notes/read-receipts`: List who has read the journal |
| `mark_journal_read` | yes | `POST /organizations/{id}/journal-notes/mark-read`: Mark the journal read |
| `get_journal_note` |  | `GET /organizations/{id}/journal-notes/{journalNoteId}`: Get a journal note |
| `delete_journal_note` | deletes | `DELETE /organizations/{id}/journal-notes/{journalNoteId}`: Delete a journal note |
| `update_journal_note` | yes | `PATCH /organizations/{id}/journal-notes/{journalNoteId}`: Edit a journal note |
| `pin_journal_note` | yes | `POST /organizations/{id}/journal-notes/{journalNoteId}/pin`: Pin a journal note |
| `unpin_journal_note` | yes | `POST /organizations/{id}/journal-notes/{journalNoteId}/unpin`: Unpin a journal note |
| `list_journal_note_revisions` |  | `GET /organizations/{id}/journal-notes/{journalNoteId}/revisions`: List a journal note's prior versions |
| `add_journal_note_reaction` | yes | `PUT /organizations/{id}/journal-notes/{journalNoteId}/reactions/{reactionId}`: React to a journal note |
| `remove_journal_note_reaction` | deletes | `DELETE /organizations/{id}/journal-notes/{journalNoteId}/reactions/{reactionId}`: Take back a reaction to a journal note |
| `get_journal_unread_summary` |  | `GET /me/journal/unread-summary`: Count what the caller has not read in the journals |
| `get_einvoicing` |  | `GET /organizations/{id}/einvoicing`: Get the organization's e-invoicing |
| `sync_einvoicing` | yes | `POST /organizations/{id}/einvoicing/sync`: Read the verification statuses from SuperPDP |
| `get_einvoicing_address` |  | `GET /organizations/{id}/einvoicing/address`: Get the organization's electronic address |
| `replace_einvoicing_address` | yes | `PUT /organizations/{id}/einvoicing/address`: Choose the organization's electronic address |
| `get_company_einvoicing_routing` |  | `GET /organizations/{id}/companies/{companyId}/einvoicing-routing`: Get a customer's e-invoicing routing |
| `replace_company_einvoicing_routing` | yes | `PUT /organizations/{id}/companies/{companyId}/einvoicing-routing`: Choose a customer's electronic address |
| `get_invoice_einvoice` |  | `GET /organizations/{id}/invoices/{invoiceId}/einvoice`: Get an invoice's e-invoice |
| `submit_invoice_einvoice` | yes | `POST /organizations/{id}/invoices/{invoiceId}/submit-einvoice`: Submit an invoice through the e-invoicing network |
| `list_outgoing_einvoice_failures` |  | `GET /organizations/{id}/einvoices/outgoing-failures`: List the failed submissions |
| `list_incoming_einvoices` |  | `GET /organizations/{id}/incoming-einvoices`: List the incoming e-invoices |
| `get_incoming_einvoice` |  | `GET /organizations/{id}/incoming-einvoices/{incomingEinvoiceId}`: Get an incoming e-invoice |
| `accept_incoming_einvoice` | yes | `POST /organizations/{id}/incoming-einvoices/{incomingEinvoiceId}/accept`: Accept an incoming e-invoice |
| `refuse_incoming_einvoice` | yes | `POST /organizations/{id}/incoming-einvoices/{incomingEinvoiceId}/refuse`: Refuse an incoming e-invoice |
| `dispute_incoming_einvoice` | yes | `POST /organizations/{id}/incoming-einvoices/{incomingEinvoiceId}/dispute`: Dispute an incoming e-invoice |
| `accept_incoming_einvoice_partially` | yes | `POST /organizations/{id}/incoming-einvoices/{incomingEinvoiceId}/accept-partially`: Accept an incoming e-invoice in part |
| `mark_incoming_einvoice_paid` | yes | `POST /organizations/{id}/incoming-einvoices/{incomingEinvoiceId}/mark-paid`: Mark an incoming e-invoice paid |
| `get_payments_account` |  | `GET /organizations/{id}/payments-account`: Get the organization's Stripe account |
| `get_online_payment_setting` |  | `GET /organizations/{id}/payments-account/online-payment`: Get the online payment of invoices |
| `replace_online_payment_setting` | yes | `PUT /organizations/{id}/payments-account/online-payment`: Turn the online payment of invoices on or off |
| `list_sepa_fees` |  | `GET /organizations/{id}/payments-account/sepa-fees`: List the SEPA debits' fees |
| `get_sepa_quota` |  | `GET /organizations/{id}/payments-account/sepa-quota`: Get the SEPA quota |
| `get_company_sepa_mandate` |  | `GET /organizations/{id}/companies/{companyId}/sepa-mandate`: Get a customer's SEPA mandate |
| `create_sepa_mandate_invitation` | yes | `POST /organizations/{id}/companies/{companyId}/sepa-mandate/invitation`: Invite a customer to sign a SEPA mandate |
| `revoke_sepa_mandate` | yes | `POST /organizations/{id}/companies/{companyId}/sepa-mandate/revoke`: Revoke a customer's SEPA mandate |
| `debit_invoice` | yes | `POST /organizations/{id}/invoices/{invoiceId}/debit`: Debit an invoice by SEPA |
| `refund_invoice` | yes | `POST /organizations/{id}/invoices/{invoiceId}/refund`: Refund an invoice's Stripe payments |
| `get_invoice_payment_status` |  | `GET /organizations/{id}/invoices/{invoiceId}/payment-status`: Get an invoice's payment status |
| `list_chart_accounts` |  | `GET /organizations/{id}/chart-accounts`: List the chart of accounts |
| `list_chart_account_mappings` |  | `GET /organizations/{id}/chart-account-mappings`: List the account mappings |
| `list_journal_entries` |  | `GET /organizations/{id}/journal-entries`: List the journal entries |
| `get_journal_entry` |  | `GET /organizations/{id}/journal-entries/{journalEntryId}`: Get a journal entry |
| `list_journal_lines` |  | `GET /organizations/{id}/journal-lines`: List the journal lines |
| `list_fiscal_years` |  | `GET /organizations/{id}/fiscal-years`: List the fiscal years |
| `get_fiscal_year` |  | `GET /organizations/{id}/fiscal-years/{fiscalYearId}`: Get a fiscal year |
| `get_trial_balance` |  | `GET /organizations/{id}/reports/trial-balance`: Get the trial balance |
| `get_general_ledger` |  | `GET /organizations/{id}/reports/general-ledger`: Get the general ledger of an account |
| `get_financial_statements` |  | `GET /organizations/{id}/reports/financial-statements`: Get the financial statements |
| `get_vat_return` |  | `GET /organizations/{id}/reports/vat-return`: Get the VAT return |
| `get_ledger_integrity` |  | `GET /organizations/{id}/reports/ledger-integrity`: Check the ledger's integrity |
| `list_vat_declarations` |  | `GET /organizations/{id}/vat-declarations`: List a year's VAT declarations |
| `get_vat_declaration` |  | `GET /organizations/{id}/vat-declarations/{vatDeclarationId}`: Get a VAT declaration |
| `get_vat_declaration_box_sources` |  | `GET /organizations/{id}/vat-declarations/{vatDeclarationId}/box-sources`: Get the lines behind a box of a VAT declaration |
| `delete_journal_attachment` | deletes | `DELETE /organizations/{id}/journal-attachments/{journalAttachmentId}`: Cancel an upload |
| `get_journal_attachment_transcript` |  | `GET /organizations/{id}/journal-attachments/{journalAttachmentId}/transcript`: Read the transcript of a voice note |
| `request_journal_attachment_transcript` | yes | `POST /organizations/{id}/journal-attachments/{journalAttachmentId}/transcript`: Transcribe a voice note |
| `rotate_journal_attachment` | yes | `POST /organizations/{id}/journal-attachments/{journalAttachmentId}/rotate`: Rotate a photo of a note |
| `get_me_chat_unread_summary` |  | `GET /me/chat/unread-summary`: Count what the caller has not read in the discussions |
| `get_me_chat_inbox` |  | `GET /me/chat/inbox`: Get what is waiting for the caller |
| `get_me_chat_messages` |  | `GET /me/chat-messages`: Search the messages of all the caller's channels |
| `get_me_chat_blocked_users` |  | `GET /me/chat/blocked-users`: List the people the caller blocked |
| `block_chat_user` | yes | `PUT /me/chat/blocked-users/{userId}`: Block a person |
| `unblock_chat_user` | deletes | `DELETE /me/chat/blocked-users/{userId}`: Unblock a person |
| `list_chat_channels` |  | `GET /organizations/{id}/chat-channels`: List the organization's channels |
| `create_chat_channel` | yes | `POST /organizations/{id}/chat-channels`: Create a channel |
| `get_me_chat_channels` |  | `GET /me/chat-channels`: List the caller's channels |
| `get_me_chat_channel` |  | `GET /me/chat-channels/{chatChannelId}`: Get a channel |
| `update_me_chat_channel` | yes | `PATCH /me/chat-channels/{chatChannelId}`: Edit a channel |
| `archive_chat_channel` | yes | `POST /me/chat-channels/{chatChannelId}/archive`: Archive a channel |
| `unarchive_chat_channel` | yes | `POST /me/chat-channels/{chatChannelId}/unarchive`: Restore an archived channel |
| `join_chat_channel` | yes | `POST /me/chat-channels/{chatChannelId}/join`: Join a public channel |
| `leave_chat_channel` | yes | `POST /me/chat-channels/{chatChannelId}/leave`: Leave a channel |
| `add_chat_channel_member` | yes | `PUT /me/chat-channels/{chatChannelId}/members/{userId}`: Add a member to a channel |
| `remove_chat_channel_member` | deletes | `DELETE /me/chat-channels/{chatChannelId}/members/{userId}`: Remove a member from a channel |
| `set_chat_channel_notification_level` | yes | `PUT /me/chat-channels/{chatChannelId}/notification-level`: Set the notification level of a channel |
| `mark_chat_channel_read` | yes | `POST /me/chat-channels/{chatChannelId}/mark-read`: Mark a channel read |
| `list_chat_channel_read_receipts` |  | `GET /me/chat-channels/{chatChannelId}/read-receipts`: List who has read a channel |
| `list_chat_channel_activity` |  | `GET /me/chat-channels/{chatChannelId}/activity`: Count the messages per day |
| `list_chat_document_references` |  | `GET /organizations/{id}/chat-document-references`: Search the documents a message may refer to |
| `list_chat_messages` |  | `GET /me/chat-channels/{chatChannelId}/messages`: List a channel's messages |
| `create_chat_message` | yes | `POST /me/chat-channels/{chatChannelId}/messages`: Write a message |
| `get_chat_message` |  | `GET /me/chat-channels/{chatChannelId}/messages/{chatMessageId}`: Get a message |
| `delete_chat_message` | deletes | `DELETE /me/chat-channels/{chatChannelId}/messages/{chatMessageId}`: Delete a message |
| `update_chat_message` | yes | `PATCH /me/chat-channels/{chatChannelId}/messages/{chatMessageId}`: Edit a message |
| `add_chat_message_reaction` | yes | `PUT /me/chat-channels/{chatChannelId}/messages/{chatMessageId}/reactions/{reactionId}`: React to a message |
| `remove_chat_message_reaction` | deletes | `DELETE /me/chat-channels/{chatChannelId}/messages/{chatMessageId}/reactions/{reactionId}`: Take back a reaction to a message |
| `report_chat_message` | yes | `POST /me/chat-channels/{chatChannelId}/messages/{chatMessageId}/report`: Report a message |
| `get_chat_message_link_preview` |  | `GET /me/chat-channels/{chatChannelId}/messages/{chatMessageId}/link-preview`: Get the card of a link in a message |
| `get_chat_thread` |  | `GET /me/chat-channels/{chatChannelId}/messages/{chatMessageId}/thread`: Get a thread |
| `follow_chat_thread` | yes | `POST /me/chat-channels/{chatChannelId}/messages/{chatMessageId}/follow-thread`: Follow a thread |
| `unfollow_chat_thread` | yes | `POST /me/chat-channels/{chatChannelId}/messages/{chatMessageId}/unfollow-thread`: Stop following a thread |
| `mark_chat_thread_read` | yes | `POST /me/chat-channels/{chatChannelId}/messages/{chatMessageId}/mark-thread-read`: Mark a thread read |
| `delete_chat_attachment` | deletes | `DELETE /me/chat-channels/{chatChannelId}/attachments/{chatAttachmentId}`: Cancel an upload |
| `get_chat_attachment_transcript` |  | `GET /me/chat-channels/{chatChannelId}/attachments/{chatAttachmentId}/transcript`: Read the transcript of a voice note |
| `request_chat_attachment_transcript` | yes | `POST /me/chat-channels/{chatChannelId}/attachments/{chatAttachmentId}/transcript`: Transcribe a voice note |
| `rotate_chat_attachment` | yes | `POST /me/chat-channels/{chatChannelId}/attachments/{chatAttachmentId}/rotate`: Rotate a photo of a message |
| `set_me_presence` | yes | `PUT /me/presence`: Declare a device's presence |
| `get_me_presence_settings` |  | `GET /me/presence/settings`: Get the caller's presence settings |
| `update_me_presence_settings` | yes | `PATCH /me/presence/settings`: Change the caller's presence settings |
| `get_organization_presence` |  | `GET /organizations/{id}/presence`: Get who is there in an organization |
| `signal_chat_typing` | yes | `POST /me/chat-channels/{chatChannelId}/typing`: Say the caller is typing in a channel |

Apache-2.0. Generated by `sdk/generator` from the API's OpenAPI document.
