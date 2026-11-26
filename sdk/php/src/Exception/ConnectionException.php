<?php

// Copied by sdk/generator from sdk/generator/templates/php/src/Exception/ConnectionException.php: edit the template.

declare(strict_types=1);

namespace Myle\Exception;

/**
 * The request got no answer: the network, DNS or TLS failed, or the body was cut short. Retried first when the call
 * is safe to repeat; `getPrevious()` is the HTTP client's exception.
 */
class ConnectionException extends MyleException
{
}
