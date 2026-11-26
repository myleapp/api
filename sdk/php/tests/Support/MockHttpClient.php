<?php

declare(strict_types=1);

namespace Myle\Tests\Support;

use Nyholm\Psr7\Response;
use Psr\Http\Client\ClientInterface;
use Psr\Http\Message\RequestInterface;
use Psr\Http\Message\ResponseInterface;

/**
 * A PSR-18 client replaying the fixtures (no socket, no network), or what a test's handler answers. It records every
 * request; `attempt` counts the requests to the same method and path.
 */
final class MockHttpClient implements ClientInterface
{
    /** @var list<RequestInterface> */
    public array $received = [];

    /** @var (\Closure(RequestInterface, int): ?ResponseInterface)|null */
    private ?\Closure $handler = null;

    /**
     * @param (\Closure(RequestInterface, int): ?ResponseInterface)|null $handler Null (or a null answer): the fixture.
     */
    public function on(?\Closure $handler): self
    {
        $this->handler = $handler;
        $this->received = [];

        return $this;
    }

    public function sendRequest(RequestInterface $request): ResponseInterface
    {
        $this->received[] = $request;
        $attempt = count(array_filter(
            $this->received,
            static fn (RequestInterface $r): bool => $r->getMethod() === $request->getMethod()
                && $r->getUri()->getPath() === $request->getUri()->getPath(),
        ));
        $reply = $this->handler !== null ? ($this->handler)($request, $attempt) : null;
        $reply ??= self::fixture($request);
        if (!$reply->hasHeader('Myle-Request-Id')) {
            $reply = $reply->withHeader('Myle-Request-Id', Fixtures::requestId());
        }

        return $reply;
    }

    /** The JSON body of the i-th request, objects as stdClass (null without a body). */
    public function body(int $i): mixed
    {
        $text = (string) $this->received[$i]->getBody();

        return $text === '' ? null : json_decode($text, false, 512, JSON_THROW_ON_ERROR);
    }

    /** The JSON body of the i-th request as arrays. */
    public function bodyArray(int $i): mixed
    {
        $text = (string) $this->received[$i]->getBody();

        return $text === '' ? null : json_decode($text, true, 512, JSON_THROW_ON_ERROR);
    }

    public function last(): RequestInterface
    {
        $last = end($this->received);
        if ($last === false) {
            throw new \LogicException('no request');
        }

        return $last;
    }

    /**
     * The values of a query parameter of a request, in order (`tag=a&tag=b` → [a, b]).
     *
     * @return list<string>
     */
    public static function queryValues(RequestInterface $request, string $name): array
    {
        $out = [];
        foreach (explode('&', $request->getUri()->getQuery()) as $pair) {
            if ($pair === '') {
                continue;
            }
            [$k, $v] = array_pad(explode('=', $pair, 2), 2, '');
            if (rawurldecode($k) === $name) {
                $out[] = rawurldecode($v);
            }
        }

        return $out;
    }

    /** @param array<string, string|list<string>> $headers */
    public static function json(int $status, mixed $body, array $headers = []): ResponseInterface
    {
        return new Response($status, ['Content-Type' => 'application/json'] + $headers, json_encode($body, JSON_THROW_ON_ERROR));
    }

    /**
     * @param array<string, mixed> $context
     *
     * @return array<string, mixed>
     */
    public static function envelope(string $code, array $context = []): array
    {
        return ['code' => $code, 'context' => $context === [] ? new \stdClass() : $context, 'error' => "{$code}!", 'request_id' => 'REQ'];
    }

    private static function fixture(RequestInterface $request): ResponseInterface
    {
        $path = $request->getUri()->getPath();
        $accept = $request->getHeaderLine('Accept');
        foreach (Fixtures::files() as $file) {
            if ($file['method'] === $request->getMethod() && Fixtures::concretePath($file) === $path && $file['accept'] === $accept) {
                $success = Fixtures::map($file['success']);
                /** @var array<string, string> $headers */
                $headers = Fixtures::map($success['headers']);

                return new Response(Fixtures::int($success['status']), $headers, Fixtures::fileBytes($file));
            }
        }
        foreach (Fixtures::operations() as $op) {
            if ($op['method'] !== $request->getMethod() || Fixtures::concretePath($op) !== $path) {
                continue;
            }
            $success = Fixtures::map($op['success']);
            /** @var array<string, string> $headers */
            $headers = Fixtures::map($success['headers']);
            if (array_key_exists('body', $success)) {
                return self::json(Fixtures::int($success['status']), $success['body'], $headers);
            }

            return new Response(Fixtures::int($success['status']), $headers);
        }

        return self::json(404, self::envelope('core.not-found'));
    }
}
