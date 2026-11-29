<?php

declare(strict_types=1);

namespace Myle\Tests\Support;

use Myle\Client;
use Nyholm\Psr7\Factory\Psr17Factory;

abstract class TestCase extends \PHPUnit\Framework\TestCase
{
    protected MockHttpClient $mock;

    /** @var list<float> The waits the client asked for, in seconds (nothing really sleeps). */
    protected array $slept = [];

    protected function setUp(): void
    {
        $this->mock = new MockHttpClient();
        $this->slept = [];
    }

    /**
     * A client on the mock: key `test-key`, no deprecation notice, waits recorded.
     *
     * @param array<string, mixed> $options More constructor arguments.
     */
    protected function client(array $options = []): Client
    {
        $factory = new Psr17Factory();
        $arguments = $options + [
            'apiKey' => 'test-key',
            'baseUrl' => Fixtures::BASE_URL,
            'onDeprecation' => null,
            'httpClient' => $this->mock,
            'requestFactory' => $factory,
            'streamFactory' => $factory,
            'sleeper' => function (float $seconds): void {
                $this->slept[] = $seconds;
            },
        ];

        return new Client(...$arguments); // @phpstan-ignore argument.type (the tests' arguments, by name)
    }

    /** A public property of a resource or client, by name. */
    protected static function property(object $node, string $name): object
    {
        $value = get_object_vars($node)[$name] ?? null;
        self::assertIsObject($value, "no property {$name} on " . $node::class);

        return $value;
    }

    /**
     * Calls a method by name with positional ids and named parameters.
     *
     * @param list<mixed> $ids
     * @param array<string, mixed> $params
     */
    protected static function invoke(object $node, string $method, array $ids, array $params = []): mixed
    {
        $callable = [$node, $method];
        self::assertTrue(is_callable($callable), "no method {$method} on " . $node::class);

        return call_user_func_array($callable, [...$ids, ...$params]);
    }

    /**
     * The resource object an operation's fixture reaches: `$client->organization(id)->articles->barcodes`.
     *
     * @param array<string, mixed> $op
     */
    protected static function resourceOf(Client $client, array $op): object
    {
        $call = Fixtures::map($op['call']);
        $node = match ($call['scope']) {
            'organization' => $client->organization(Fixtures::string($call['organizationId'])),
            'me' => $client->me,
            default => $client,
        };
        foreach (Fixtures::list($call['accessors']) as $accessor) {
            $node = self::property($node, Fixtures::string($accessor));
        }

        return $node;
    }
}
