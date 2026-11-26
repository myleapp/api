<?php

// Copied by sdk/generator from sdk/generator/templates/php/src/Exception/BadGatewayException.php: edit the template.

declare(strict_types=1);

namespace Myle\Exception;

/** 502: a service the API relies on refused (the e-invoicing platform, Stripe…). */
class BadGatewayException extends InternalServerException
{
}
