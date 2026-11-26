<?php

// Copied by sdk/generator from sdk/generator/templates/php/src/Exception/PreconditionFailedException.php: edit the template.

declare(strict_types=1);

namespace Myle\Exception;

/** 412: the `ifMatch` sent is stale: read the resource again, then retry with its new etag. */
class PreconditionFailedException extends ApiException
{
}
