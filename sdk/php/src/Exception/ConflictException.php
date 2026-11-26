<?php

// Copied by sdk/generator from sdk/generator/templates/php/src/Exception/ConflictException.php: edit the template.

declare(strict_types=1);

namespace Myle\Exception;

/** 409: the request conflicts with the current state (a number taken, a request still running…). */
class ConflictException extends ApiException
{
}
