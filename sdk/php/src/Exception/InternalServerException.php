<?php

// Copied by sdk/generator from sdk/generator/templates/php/src/Exception/InternalServerException.php: edit the template.

declare(strict_types=1);

namespace Myle\Exception;

/** 500: and any other 5xx: the API failed; already retried when the call is safe to repeat. */
class InternalServerException extends ApiException
{
}
