<?php

// Copied by sdk/generator from sdk/generator/templates/php/src/Core/HttpClients.php: edit the template.

declare(strict_types=1);

namespace Myle\Core;

use Http\Discovery\Psr18ClientDiscovery;
use Psr\Http\Client\ClientInterface;

/**
 * @internal The PSR-18 client the SDK builds when none is given, with the timeout applied.
 *
 * PSR-18 has no timeout, so the SDK sets it on the clients it knows how to configure: Guzzle 7+ (`timeout` and
 * `connect_timeout`) and Symfony HttpClient (`timeout`, idle, and `max_duration`, the whole exchange). Any other client
 * found by php-http/discovery keeps its own timeouts. A client you pass yourself is used as it is: configure its
 * timeout there.
 */
final class HttpClients
{
    /** A client whose attempts are bounded by `$timeout` seconds (0 or INF: unbounded). */
    public static function create(float $timeout): ClientInterface
    {
        $bounded = $timeout > 0 && is_finite($timeout);
        $guzzle = 'GuzzleHttp\\Client';
        if (class_exists($guzzle)) {
            $client = new $guzzle($bounded ? ['timeout' => $timeout, 'connect_timeout' => $timeout] : []);
            if ($client instanceof ClientInterface) { // @phpstan-ignore instanceof.alwaysTrue (Guzzle 6 is no PSR-18 client)
                return $client;
            }
        }
        $symfony = 'Symfony\\Component\\HttpClient\\HttpClient';
        $psr18 = 'Symfony\\Component\\HttpClient\\Psr18Client';
        $create = [$symfony, 'create'];
        if (class_exists($symfony) && class_exists($psr18) && is_callable($create)) {
            $client = new $psr18($create($bounded ? ['timeout' => $timeout, 'max_duration' => $timeout] : []));
            if ($client instanceof ClientInterface) {
                return $client;
            }
        }

        return Psr18ClientDiscovery::find();
    }
}
