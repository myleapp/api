<?php

// Copied by sdk/generator from sdk/generator/templates/php/src/NotGiven.php: edit the template.

declare(strict_types=1);

namespace Myle;

/**
 * The default of an optional body member: left out of the request.
 *
 * A merge patch (`update`) tells three things apart: a member left out is not changed, `null` clears it, a value
 * sets it. PHP has no "not passed" for a named argument, so the optional members default to `NotGiven::Value`,
 * which the SDK drops before sending; `null` is sent as JSON `null`.
 *
 * ```php
 * $products->update('product_…', accountingNumber: null);   // clears accountingNumber, leaves the rest
 * ```
 */
enum NotGiven
{
    case Value;
}
