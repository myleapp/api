<?php

// Copied by sdk/generator from sdk/generator/templates/php/src/Core/Transport.php: edit the template.

declare(strict_types=1);

namespace Myle\Core;

use Http\Discovery\Psr17FactoryDiscovery;
use Myle\DeprecationNotice;
use Myle\Exception\ApiException;
use Myle\Exception\ConnectionException;
use Myle\Exception\MyleException;
use Myle\Exception\TimeoutException;
use Myle\FileDownload;
use Myle\MyleObject;
use Myle\NotGiven;
use Myle\ResponseInfo;
use Psr\Http\Client\ClientExceptionInterface;
use Psr\Http\Client\ClientInterface;
use Psr\Http\Client\NetworkExceptionInterface;
use Psr\Http\Message\RequestFactoryInterface;
use Psr\Http\Message\RequestInterface;
use Psr\Http\Message\ResponseInterface;
use Psr\Http\Message\StreamFactoryInterface;

/**
 * @internal The HTTP layer every resource calls: authentication, `Myle-API-Version`, `Myle-Client`,
 * `Idempotency-Key`, `If-Match`, retries with backoff (honoring `Retry-After`), error answers thrown as typed
 * exceptions and the one-time `Deprecation` / `Sunset` notice. On any PSR-18 client.
 */
final class Transport
{
    public const DEFAULT_BASE_URL = 'https://api.myleapp.fr';
    public const DEFAULT_TIMEOUT = 60.0;
    public const DEFAULT_MAX_RETRIES = 2;
    /** A `Retry-After` longer than this is not waited for: the exception is thrown, with its `retryAfter`. */
    public const MAX_RETRY_AFTER_SECONDS = 60.0;

    public readonly ?string $apiKey;
    public readonly string $baseUrl;
    /** @var array<string, ClientInterface> SDK-built clients, by timeout. */
    private array $clients = [];
    /** @var array<string, true> The operations already noticed as deprecated. */
    private array $warned = [];
    private ?RequestFactoryInterface $requestFactory;
    private ?StreamFactoryInterface $streamFactory;
    /** @var (\Closure(DeprecationNotice): mixed)|null */
    private readonly ?\Closure $onDeprecation;
    /** @var \Closure(float): mixed */
    private readonly \Closure $sleeper;

    /**
     * @param array<string, string> $defaultHeaders
     * @param array<string, class-string<ApiException>> $errorClasses
     */
    public function __construct(
        ?string $apiKey,
        public readonly string $apiVersion,
        ?string $baseUrl,
        public readonly int $maxRetries,
        public readonly float $timeout,
        public readonly ?string $acceptLanguage,
        private readonly array $defaultHeaders,
        callable|NotGiven|null $onDeprecation,
        private readonly string $myleClient,
        private readonly array $errorClasses,
        private readonly ?ClientInterface $httpClient = null,
        ?RequestFactoryInterface $requestFactory = null,
        ?StreamFactoryInterface $streamFactory = null,
        ?callable $sleeper = null,
    ) {
        if (preg_match('/^\d{4}-\d{2}-\d{2}$/', $apiVersion) !== 1) {
            throw new MyleException("apiVersion must be a date, YYYY-MM-DD: {$apiVersion}");
        }
        $this->apiKey = self::nonEmpty($apiKey) ?? self::env('MYLE_API_KEY');
        $this->baseUrl = rtrim(self::nonEmpty($baseUrl) ?? self::env('MYLE_BASE_URL') ?? self::DEFAULT_BASE_URL, '/');
        $this->requestFactory = $requestFactory;
        $this->streamFactory = $streamFactory;
        $this->onDeprecation = $onDeprecation === NotGiven::Value
            ? self::defaultDeprecation(...)
            : ($onDeprecation === null ? null : $onDeprecation(...));
        $this->sleeper = $sleeper === null
            ? static function (float $seconds): void {
                usleep((int) round($seconds * 1_000_000));
            }
            : $sleeper(...);
    }

    /**
     * Sends the call, retrying what is safe to retry, and answers the decoded JSON body with the response.
     *
     * @return array{0: mixed, 1: ResponseInfo}
     */
    public function request(Call $call): array
    {
        [$text, $info] = $this->send($call);

        return [Json::decode($text), $info];
    }

    /** Sends a call whose answer is a file (`Accept: application/pdf`). */
    public function download(Call $call): FileDownload
    {
        [$bytes, $info] = $this->send($call);

        return FileDownload::fromResponse($bytes, $info, $call->accept ?? 'application/octet-stream');
    }

    /**
     * @return array{0: string, 1: ResponseInfo}
     */
    private function send(Call $call): array
    {
        $headers = $this->headers($call);
        $body = $call->rawBody ?? ($call->body === null
            ? null
            : json_encode($call->body, JSON_THROW_ON_ERROR | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE | JSON_PRESERVE_ZERO_FRACTION));
        $maxRetries = $call->options->maxRetries ?? $this->maxRetries;
        $timeout = $call->options->timeout ?? $this->timeout;
        $url = $this->baseUrl . $call->path . Encode::query($call->query);
        $attempt = 0;
        while (true) {
            $retriesLeft = $attempt < $maxRetries;
            $request = $this->build($call->method, $url, $headers, $body);
            try {
                $response = $this->client($timeout)->sendRequest($request);
                $text = self::read($response);
            } catch (NetworkExceptionInterface|BodyException $e) {
                if ($call->retrySafe && $retriesLeft) {
                    ($this->sleeper)(self::backoff($attempt));
                    ++$attempt;
                    continue;
                }
                $cause = $e instanceof BodyException ? ($e->getPrevious() ?? $e) : $e;
                if (self::isTimeout($cause)) {
                    throw new TimeoutException("No answer to {$call->method} {$call->pathTemplate} within {$timeout} s: {$cause->getMessage()}", 0, $cause);
                }
                throw new ConnectionException("The request to {$call->method} {$call->pathTemplate} failed: {$cause->getMessage()}", 0, $cause);
            } catch (ClientExceptionInterface $e) {
                throw new ConnectionException("The request to {$call->method} {$call->pathTemplate} could not be sent: {$e->getMessage()}", 0, $e);
            }
            $info = ResponseInfo::fromResponse($response);
            $this->notice($call, $info);
            $status = $response->getStatusCode();
            if ($status >= 200 && $status < 300) {
                return [$text, $info];
            }
            $error = ErrorFactory::fromResponse($status, $text, $info, $this->errorClasses);
            $wait = $error->retryAfter;
            if (self::retryable($call, $error) && $retriesLeft && ($wait === null || $wait <= self::MAX_RETRY_AFTER_SECONDS)) {
                ($this->sleeper)($wait ?? self::backoff($attempt));
                ++$attempt;
                continue;
            }
            throw $error;
        }
    }

    /**
     * @return array<string, string>
     */
    private function headers(Call $call): array
    {
        if ($call->authenticated && $this->apiKey === null) {
            throw new MyleException('No API key: pass apiKey to the client or set the MYLE_API_KEY environment variable.');
        }
        $headers = [
            'Accept' => $call->accept ?? 'application/json',
            'Myle-API-Version' => $this->apiVersion,
            'Myle-Client' => $this->myleClient,
        ];
        foreach ($this->defaultHeaders as $name => $value) {
            $headers[$name] = $value;
        }
        if ($this->apiKey !== null) {
            $headers['Authorization'] = "Bearer {$this->apiKey}";
        }
        $language = $call->options->acceptLanguage ?? $this->acceptLanguage;
        if ($language !== null && $language !== '') {
            $headers['Accept-Language'] = $language;
        }
        if ($call->body !== null || $call->rawBody !== null) {
            $headers['Content-Type'] = $call->contentType ?? 'application/json';
        }
        if ($call->idempotent) {
            // One key per call, chosen before the first attempt: every retry sends the same one.
            $headers['Idempotency-Key'] = $call->idempotencyKey ?? self::uuid4();
        }
        $etag = $call->ifMatch instanceof MyleObject ? $call->ifMatch->etag() : $call->ifMatch;
        if ($etag !== null) {
            $headers['If-Match'] = $etag;
        }
        foreach ($call->options->headers ?? [] as $name => $value) {
            $headers[$name] = $value;
        }

        return $headers;
    }

    /**
     * @param array<string, string> $headers
     */
    private function build(string $method, string $url, array $headers, ?string $body): RequestInterface
    {
        $this->requestFactory ??= Psr17FactoryDiscovery::findRequestFactory();
        $request = $this->requestFactory->createRequest($method, $url);
        foreach ($headers as $name => $value) {
            $request = $request->withHeader($name, $value);
        }
        if ($body !== null) {
            $this->streamFactory ??= Psr17FactoryDiscovery::findStreamFactory();
            $request = $request->withBody($this->streamFactory->createStream($body));
        }

        return $request;
    }

    private function client(float $timeout): ClientInterface
    {
        if ($this->httpClient !== null) {
            return $this->httpClient;
        }

        return $this->clients["timeout:{$timeout}"] ??= HttpClients::create($timeout);
    }

    private static function read(ResponseInterface $response): string
    {
        try {
            return (string) $response->getBody()->getContents();
        } catch (\RuntimeException $e) {
            throw new BodyException('The response body could not be read: ' . $e->getMessage(), 0, $e);
        }
    }

    private static function retryable(Call $call, ApiException $error): bool
    {
        return $error->status === 429 // refused before anything ran
            || $error->errorCode === 'core.idempotency-key-in-use' // the first call with this key still runs
            || ($call->retrySafe && ($error->status >= 500 || $error->status === 408));
    }

    private function notice(Call $call, ResponseInfo $info): void
    {
        $deprecation = $info->header('Deprecation');
        $sunset = $info->header('Sunset');
        if (($deprecation === null && $sunset === null) || $this->onDeprecation === null) {
            return;
        }
        if (isset($this->warned[$call->operationId])) {
            return;
        }
        $this->warned[$call->operationId] = true;
        $link = null;
        if (preg_match('/<([^>]+)>\s*;\s*rel="?deprecation"?/i', $info->header('Link') ?? '', $m) === 1) {
            $link = $m[1];
        }
        ($this->onDeprecation)(new DeprecationNotice(
            $call->operationId,
            $call->method,
            $call->pathTemplate,
            $this->apiVersion,
            $deprecation,
            $sunset,
            $link,
        ));
    }

    private static function defaultDeprecation(DeprecationNotice $notice): void
    {
        $sunset = $notice->sunset !== null ? " and served until {$notice->sunset}" : '';
        $link = $notice->link !== null ? ": {$notice->link}" : '.';
        trigger_error(
            "Myle API: {$notice->method} {$notice->path} ({$notice->operationId}) answered with the behavior of "
            . "Myle-API-Version {$notice->apiVersion}, which is deprecated{$sunset}. Move to a newer apiVersion{$link}",
            E_USER_DEPRECATED,
        );
    }

    /** `Retry-After` in seconds: a number of seconds or an HTTP date; null when absent or unreadable. */
    public static function parseRetryAfter(?string $value): ?float
    {
        if ($value === null || trim($value) === '') {
            return null;
        }
        $value = trim($value);
        if (is_numeric($value)) {
            return max(0.0, (float) $value);
        }
        $when = strtotime($value);
        if ($when === false) {
            return null;
        }

        return max(0.0, (float) $when - microtime(true));
    }

    /** Exponential backoff with jitter: about 0.5 s, 1 s, 2 s… up to 8 s, each shortened by up to a quarter. */
    public static function backoff(int $attempt): float
    {
        return min(8.0, 0.5 * 2 ** $attempt) * (1 - mt_rand() / mt_getrandmax() * 0.25);
    }

    private static function isTimeout(\Throwable $e): bool
    {
        return preg_match('/timed?[ -]?out|timeout|cURL error 28/i', $e->getMessage()) === 1;
    }

    private static function uuid4(): string
    {
        $bytes = random_bytes(16);
        $bytes[6] = chr((ord($bytes[6]) & 0x0F) | 0x40);
        $bytes[8] = chr((ord($bytes[8]) & 0x3F) | 0x80);

        return vsprintf('%s%s-%s-%s-%s-%s%s%s', str_split(bin2hex($bytes), 4));
    }

    private static function nonEmpty(?string $value): ?string
    {
        return $value === null || $value === '' ? null : $value;
    }

    private static function env(string $name): ?string
    {
        $value = getenv($name);
        if (is_string($value) && $value !== '') {
            return $value;
        }
        $value = $_ENV[$name] ?? $_SERVER[$name] ?? null;

        return is_string($value) && $value !== '' ? $value : null;
    }
}
