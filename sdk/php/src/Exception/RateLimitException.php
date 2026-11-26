<?php

// Copied by sdk/generator from sdk/generator/templates/php/src/Exception/RateLimitException.php: edit the template.

declare(strict_types=1);

namespace Myle\Exception;

/** 429: a rate limit of the API key is reached; already retried after `Retry-After` up to `maxRetries`. */
class RateLimitException extends ApiException
{
}
