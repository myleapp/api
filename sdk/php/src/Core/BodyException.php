<?php

// Copied by sdk/generator from sdk/generator/templates/php/src/Core/BodyException.php: edit the template.

declare(strict_types=1);

namespace Myle\Core;

/**
 * @internal A response body that could not be read (the connection dropped mid-body): handled as a network error.
 */
final class BodyException extends \RuntimeException
{
}
