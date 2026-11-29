<?php

declare(strict_types=1);

namespace Myle\Tests;

use GuzzleHttp\Exception\ConnectException;
use Myle\Client;
use Myle\Core\HttpClients;
use Myle\DeprecationNotice;
use Myle\Enum\BarcodeFormat;
use Myle\Enum\ArticleStatus;
use Myle\Exception\AuthenticationException;
use Myle\Exception\ConnectionException;
use Myle\Exception\CoreBadGatewayException;
use Myle\Exception\CoreIdempotencyKeyReusedException;
use Myle\Exception\CoreNotFoundException;
use Myle\Exception\CorePreconditionFailedException;
use Myle\Exception\CoreRateLimitedException;
use Myle\Exception\InternalServerException;
use Myle\Exception\MyleException;
use Myle\Exception\RateLimitException;
use Myle\Exception\TimeoutException;
use Myle\FileDownload;
use Myle\Model\Article;
use Myle\NotGiven;
use Myle\RequestOptions;
use Myle\Tests\Support\BrokenStream;
use Myle\Tests\Support\Fixtures;
use Myle\Tests\Support\MockHttpClient;
use Myle\Tests\Support\NetworkError;
use Myle\Tests\Support\TestCase;
use Nyholm\Psr7\Response;
use Psr\Http\Message\RequestInterface;
use Psr\Http\Message\ResponseInterface;

/**
 * The client's behavior: pagination, retries, idempotency keys, Retry-After, If-Match, merge patches, deprecation
 * notices, headers, the API key, timeouts, tolerance, file downloads. Against the mock client, no network, nothing really sleeps.
 */
final class BehaviorTest extends TestCase
{
    private const ORG = 'organization_0193a7c2-5b1e-7c3d-9f40-1a2b3c4d5e6f';
    private const ARTICLE = 'article_0193a7c2-5b1e-7c3d-9f40-1a2b3c4d5e6f';
    private const ARTICLE_PATH = '/organizations/' . self::ORG . '/articles/' . self::ARTICLE;
    private const LIST_PATH = '/organizations/' . self::ORG . '/articles';

    /** @return array<string, mixed> */
    private static function example(string $operation): array
    {
        return Fixtures::map(Fixtures::map(Fixtures::operation($operation)['success'])['body']);
    }

    /** @return array<string, mixed> */
    private static function article(int $n): array
    {
        return ['id' => "article_{$n}", 'name' => "P{$n}"] + self::example('getArticle');
    }

    // -- pagination

    private function paged(): void
    {
        $pages = [
            '' => ['data' => [self::article(1), self::article(2)], 'nextCursor' => 'c2'],
            'c2' => ['data' => [self::article(3)], 'nextCursor' => 'c3'],
            'c3' => ['data' => [self::article(4)]],
        ];
        $this->mock->on(static function (RequestInterface $r) use ($pages): ?ResponseInterface {
            if ($r->getUri()->getPath() !== self::LIST_PATH) {
                return null;
            }
            $cursor = MockHttpClient::queryValues($r, 'cursor')[0] ?? '';

            return MockHttpClient::json(200, $pages[$cursor] ?? []);
        });
    }

    /** @return list<string|null> */
    private function cursors(): array
    {
        return array_map(static fn (RequestInterface $r): ?string => MockHttpClient::queryValues($r, 'cursor')[0] ?? null, $this->mock->received);
    }

    public function testIterationFollowsNextCursorWithTheFilters(): void
    {
        $this->paged();
        $names = [];
        foreach ($this->client()->organization(self::ORG)->articles->list(status: ArticleStatus::Active, tag: ['bio', 'local']) as $article) {
            $names[] = $article->name;
        }
        self::assertSame(['P1', 'P2', 'P3', 'P4'], $names);
        self::assertSame([null, 'c2', 'c3'], $this->cursors());
        foreach ($this->mock->received as $r) {
            self::assertSame(['ACTIVE'], MockHttpClient::queryValues($r, 'status'));
            self::assertSame(['bio', 'local'], MockHttpClient::queryValues($r, 'tag'));
        }
    }

    public function testTheIteratorHasSequentialKeys(): void
    {
        $this->paged();
        $all = iterator_to_array($this->client()->organization(self::ORG)->articles->list());
        self::assertSame([0, 1, 2, 3], array_keys($all));
    }

    public function testFirstPageNextPageToArray(): void
    {
        $this->paged();
        $listing = $this->client()->organization(self::ORG)->articles->list(limit: 2);
        $first = $listing->firstPage();
        self::assertCount(2, $first->data);
        self::assertTrue($first->hasMore());
        self::assertSame('c2', $first->nextCursor);
        self::assertSame(['2'], MockHttpClient::queryValues($this->mock->received[0], 'limit'));
        $second = $first->nextPage();
        self::assertNotNull($second);
        self::assertCount(1, $second->data);
        $third = $second->nextPage();
        self::assertNotNull($third);
        self::assertFalse($third->hasMore());
        self::assertNull($third->nextPage());
        self::assertCount(3, $listing->toArray(max: 3));
        self::assertContainsOnlyInstancesOf(Article::class, $listing->toArray());
    }

    public function testAGivenCursorStartsTheListingThere(): void
    {
        $this->paged();
        $names = array_map(static fn (Article $p): string => $p->name, $this->client()->organization(self::ORG)->articles->list(cursor: 'c2')->toArray());
        self::assertSame(['P3', 'P4'], $names);
        self::assertSame(['c2', 'c3'], $this->cursors());
    }

    public function testToArrayStopsAtMaxWithoutFetchingMore(): void
    {
        $this->paged();
        self::assertCount(2, $this->client()->organization(self::ORG)->articles->list()->toArray(max: 2));
        self::assertCount(1, $this->mock->received);
        self::assertSame([], $this->client()->organization(self::ORG)->articles->list()->toArray(max: 0));
        self::assertCount(1, $this->mock->received);
    }

    public function testNothingIsRequestedBeforeIterating(): void
    {
        $this->client()->organization(self::ORG)->articles->list();
        self::assertCount(0, $this->mock->received);
    }

    public function testAListWithoutCursorIsOnePage(): void
    {
        $this->mock->on(static fn (): ResponseInterface => MockHttpClient::json(200, ['data' => ['a', 'b'], 'nextCursor' => 'ignored']));
        self::assertSame(['a', 'b'], $this->client()->organization(self::ORG)->articles->listTags()->toArray());
        self::assertCount(1, $this->mock->received);
    }

    // -- idempotency and retries

    private function create(Client $client, ?string $idempotencyKey = null): Article
    {
        return $client->organization(self::ORG)->articles->create(number: 'A1', name: 'Foin', vatRate: '5.5', idempotencyKey: $idempotencyKey);
    }

    public function testOneKeyPerCallTheSameOnRetries(): void
    {
        $this->mock->on(static fn (RequestInterface $r, int $a): ?ResponseInterface => $a === 1 ? MockHttpClient::json(503, MockHttpClient::envelope('core.unavailable')) : null);
        $created = $this->create($this->client(['maxRetries' => 2]));
        self::assertSame('article', $created->object);
        $keys = array_map(static fn (RequestInterface $r): string => $r->getHeaderLine('Idempotency-Key'), $this->mock->received);
        self::assertCount(2, $keys);
        self::assertMatchesRegularExpression('/^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/', $keys[0]);
        self::assertSame($keys[0], $keys[1]);
        self::assertSame(['number' => 'A1', 'name' => 'Foin', 'vatRate' => '5.5'], $this->mock->bodyArray(0));
        self::assertCount(1, $this->slept);
        $this->mock->on(null);
        $this->create($this->client());
        self::assertNotSame($keys[0], $this->mock->received[0]->getHeaderLine('Idempotency-Key'));
    }

    public function testAConnectionErrorIsRetriedWithTheKeyTheCallerChose(): void
    {
        $this->mock->on(static function (RequestInterface $r, int $a): ?ResponseInterface {
            if ($a === 1) {
                throw new NetworkError($r, 'Connection reset by peer');
            }

            return null;
        });
        $this->create($this->client(['maxRetries' => 1]), 'order-2026-0042');
        self::assertSame(['order-2026-0042', 'order-2026-0042'], array_map(static fn (RequestInterface $r): string => $r->getHeaderLine('Idempotency-Key'), $this->mock->received));
    }

    public function testAReplayIsTold(): void
    {
        $this->mock->on(static fn (): ResponseInterface => MockHttpClient::json(201, self::article(9), ['Myle-Idempotent-Replayed' => 'true', 'ETag' => '"7"']));
        $created = $this->create($this->client());
        self::assertTrue($created->lastResponse()?->idempotentReplayed);
        self::assertSame('"7"', $created->etag());
    }

    public function testAWriteWithoutKeyIsNotRetriedOn5xx(): void
    {
        $this->mock->on(static fn (): ResponseInterface => MockHttpClient::json(500, MockHttpClient::envelope('core.internal-error')));
        try {
            $this->client(['maxRetries' => 2])->organization(self::ORG)->articles->update(self::ARTICLE, name: 'x');
            self::fail('no exception');
        } catch (InternalServerException) {
        }
        self::assertCount(1, $this->mock->received);
    }

    public function testAGetIsRetriedOn5xxThenThrows(): void
    {
        $this->mock->on(static fn (): ResponseInterface => MockHttpClient::json(502, MockHttpClient::envelope('core.bad-gateway', ['service' => 'einvoicing'])));
        try {
            $this->client(['maxRetries' => 1])->organization(self::ORG)->articles->get(self::ARTICLE);
            self::fail('no exception');
        } catch (CoreBadGatewayException $e) {
            self::assertSame('core.bad-gateway', $e->errorCode);
            self::assertSame('einvoicing', $e->context()->service);
        }
        self::assertCount(2, $this->mock->received);
    }

    public function testIdempotencyKeyReusedIsNotRetried(): void
    {
        $this->mock->on(static fn (): ResponseInterface => MockHttpClient::json(422, MockHttpClient::envelope('core.idempotency-key-reused')));
        $this->expectException(CoreIdempotencyKeyReusedException::class);
        try {
            $this->create($this->client());
        } finally {
            self::assertCount(1, $this->mock->received);
        }
    }

    public function testIdempotencyKeyInUseIsRetriedAfterRetryAfterWithTheSameKey(): void
    {
        $this->mock->on(static fn (RequestInterface $r, int $a): ?ResponseInterface => $a === 1
            ? MockHttpClient::json(409, MockHttpClient::envelope('core.idempotency-key-in-use'), ['Retry-After' => '0'])
            : null);
        $this->create($this->client());
        self::assertCount(2, $this->mock->received);
        self::assertSame($this->mock->received[0]->getHeaderLine('Idempotency-Key'), $this->mock->received[1]->getHeaderLine('Idempotency-Key'));
        self::assertSame([0.0], $this->slept);
    }

    public function testPerCallMaxRetries(): void
    {
        $this->mock->on(static fn (): ResponseInterface => MockHttpClient::json(503, MockHttpClient::envelope('core.unavailable')));
        try {
            $this->client(['maxRetries' => 5])->me->get(options: new RequestOptions(maxRetries: 1));
            self::fail('no exception');
        } catch (\Myle\Exception\CoreUnavailableException $e) {
            self::assertSame(503, $e->status);
        }
        self::assertCount(2, $this->mock->received);
    }

    // -- 429 and Retry-After

    public function test429WaitsRetryAfterThenRetriesEvenAWrite(): void
    {
        $this->mock->on(static fn (RequestInterface $r, int $a): ?ResponseInterface => $a === 1
            ? MockHttpClient::json(429, MockHttpClient::envelope('core.rate-limited', ['policy' => 'write']), ['Retry-After' => '1'])
            : null);
        $updated = $this->client()->organization(self::ORG)->articles->update(self::ARTICLE, name: 'x');
        self::assertSame('article', $updated->object);
        self::assertCount(2, $this->mock->received);
        self::assertSame([1.0], $this->slept);
    }

    public function testRetryAfterAsAnHttpDate(): void
    {
        $date = gmdate('D, d M Y H:i:s', time() + 30) . ' GMT';
        $this->mock->on(static fn (RequestInterface $r, int $a): ?ResponseInterface => $a === 1
            ? MockHttpClient::json(429, MockHttpClient::envelope('core.rate-limited', ['policy' => 'read']), ['Retry-After' => $date])
            : null);
        $this->client()->me->get();
        self::assertCount(2, $this->mock->received);
        self::assertCount(1, $this->slept);
        self::assertGreaterThan(27.0, $this->slept[0]);
        self::assertLessThanOrEqual(30.0, $this->slept[0]);
    }

    public function testWhenRetriesRunOutTheExceptionCarriesRetryAfter(): void
    {
        $this->mock->on(static fn (): ResponseInterface => MockHttpClient::json(429, MockHttpClient::envelope('core.rate-limited', ['policy' => 'read']), ['Retry-After' => '0']));
        try {
            $this->client(['maxRetries' => 2])->organization(self::ORG)->articles->get(self::ARTICLE);
            self::fail('no exception');
        } catch (CoreRateLimitedException $e) {
            self::assertInstanceOf(RateLimitException::class, $e);
            self::assertSame('read', $e->context()->policy);
            self::assertSame(0.0, $e->retryAfter);
            self::assertSame('0', $e->header('retry-after'));
        }
        self::assertCount(3, $this->mock->received);
    }

    public function testALongRetryAfterIsNotWaitedFor(): void
    {
        foreach (['3600', gmdate('D, d M Y H:i:s', time() + 7200) . ' GMT'] as $retryAfter) {
            $this->mock->on(static fn (): ResponseInterface => MockHttpClient::json(429, MockHttpClient::envelope('core.rate-limited', ['policy' => 'read']), ['Retry-After' => $retryAfter]));
            try {
                $this->client()->organization(self::ORG)->articles->get(self::ARTICLE);
                self::fail('no exception');
            } catch (CoreRateLimitedException $e) {
                self::assertGreaterThan(60.0, $e->retryAfter);
            }
            self::assertCount(1, $this->mock->received);
            self::assertSame([], $this->slept);
        }
    }

    // -- ETag and If-Match, merge patches

    private function conditional(): void
    {
        $this->mock->on(static function (RequestInterface $r): ?ResponseInterface {
            if ($r->getUri()->getPath() !== self::ARTICLE_PATH) {
                return null;
            }
            if ($r->getMethod() === 'GET') {
                return MockHttpClient::json(200, self::article(1), ['ETag' => '"2"']);
            }
            if ($r->hasHeader('If-Match') && $r->getHeaderLine('If-Match') !== '"2"') {
                return MockHttpClient::json(412, MockHttpClient::envelope('core.precondition-failed'));
            }

            return $r->getMethod() === 'DELETE' ? new Response(204) : MockHttpClient::json(200, self::article(1), ['ETag' => '"3"']);
        });
    }

    public function testEverySingleResourceCarriesItsEtag(): void
    {
        $this->conditional();
        $p = $this->client()->organization(self::ORG)->articles->get(self::ARTICLE);
        self::assertSame('"2"', $p->etag());
        self::assertSame(Fixtures::requestId(), $p->lastResponse()?->requestId);
        self::assertSame(200, $p->lastResponse()->status);
        self::assertArrayNotHasKey('etag', $p->toArray());
    }

    public function testIfMatchTakesTheResourceOrItsEtagAnd412Throws(): void
    {
        $this->conditional();
        $articles = $this->client()->organization(self::ORG)->articles;
        $p = $articles->get(self::ARTICLE);
        $updated = $articles->update(self::ARTICLE, name: 'x', ifMatch: $p);
        self::assertSame('"2"', $this->mock->received[1]->getHeaderLine('If-Match'));
        self::assertSame('application/merge-patch+json', $this->mock->received[1]->getHeaderLine('Content-Type'));
        self::assertSame('"3"', $updated->etag());
        try {
            $articles->update(self::ARTICLE, name: 'y', ifMatch: '"1"');
            self::fail('no exception');
        } catch (CorePreconditionFailedException $e) {
            self::assertSame(412, $e->status);
        }
        try {
            $articles->delete(self::ARTICLE, ifMatch: '"1"');
            self::fail('no exception');
        } catch (CorePreconditionFailedException) {
        }
        $articles->delete(self::ARTICLE, ifMatch: '"2"');
        self::assertSame('DELETE', $this->mock->last()->getMethod());
    }

    public function testNullClearsAMemberAndNotGivenLeavesItOut(): void
    {
        $this->conditional();
        $articles = $this->client()->organization(self::ORG)->articles;
        $articles->update(self::ARTICLE, accountingNumber: null, name: 'x', tags: NotGiven::Value);
        self::assertSame(['name' => 'x', 'accountingNumber' => null], $this->mock->bodyArray(0));
        $articles->update(self::ARTICLE);
        self::assertSame('{}', (string) $this->mock->received[1]->getBody());
    }

    public function testNestedRequestObjectsAndEnumsAreSentAsOnTheWire(): void
    {
        $articles = $this->client()->organization(self::ORG)->articles;
        $articles->create(
            number: 'A1',
            name: 'Foin',
            vatRate: '5.5',
            unitPrice: ['amount' => '12.50', 'currency' => 'EUR'],
            initialStock: ['quantity' => '3', 'lot' => ['number' => 'L1', 'bestBeforeDate' => '2027-01-31']],
        );
        $body = $this->mock->bodyArray(0);
        self::assertIsArray($body);
        self::assertSame(['quantity' => '3', 'lot' => ['number' => 'L1', 'bestBeforeDate' => '2027-01-31']], $body['initialStock']);
        self::assertSame(['amount' => '12.50', 'currency' => 'EUR'], $body['unitPrice']);

        // A returned Money is accepted in place of the array; an empty nested object is `{}`.
        $article = Article::fromArray(self::article(1));
        self::assertNotNull($article->unitPrice);
        $articles->create(number: 'A2', name: 'Foin', vatRate: '5.5', unitPrice: $article->unitPrice, initialStock: []);
        self::assertStringContainsString('"unitPrice":{"amount":"12.50","currency":"EUR"}', (string) $this->mock->received[1]->getBody());
        self::assertStringContainsString('"initialStock":{}', (string) $this->mock->received[1]->getBody());

        $articles->barcodes->create(self::ARTICLE, value: '3017620422003', format: BarcodeFormat::Ean13);
        self::assertSame(['value' => '3017620422003', 'format' => 'EAN_13'], $this->mock->bodyArray(2));
    }

    // -- tolerance

    public function testUnknownMembersAndEnumValuesAreTolerated(): void
    {
        $answer = self::article(1);
        $answer['brandNewMember'] = ['x' => 1];
        $answer['barcodes'] = [['id' => 'barcode_1', 'value' => 'v', 'format' => 'DATAMATRIX', 'isPrimary' => true], ['id' => 'barcode_2', 'value' => 'w', 'format' => 'EAN_8', 'isPrimary' => false]];
        $this->mock->on(static fn (): ResponseInterface => MockHttpClient::json(200, $answer));
        $p = $this->client()->organization(self::ORG)->articles->get(self::ARTICLE);
        self::assertSame(['x' => 1], $p->get('brandNewMember'));
        self::assertTrue($p->has('brandNewMember'));
        self::assertSame(['x' => 1], $p->toArray()['brandNewMember']);
        self::assertSame('DATAMATRIX', $p->barcodes[0]->format);
        self::assertSame(BarcodeFormat::Ean8, $p->barcodes[1]->format);
        self::assertSame(ArticleStatus::Active, $p->status);
    }

    public function testUnknownCodesFallBackOnTheirStatusClass(): void
    {
        $this->mock->on(static fn (): ResponseInterface => MockHttpClient::json(401, MockHttpClient::envelope('auth.credential.something-new')));
        try {
            $this->client()->me->get();
            self::fail('no exception');
        } catch (AuthenticationException $e) {
            self::assertSame(AuthenticationException::class, $e::class);
            self::assertSame([], $e->context());
        }
        $this->mock->on(static fn (): ResponseInterface => MockHttpClient::json(404, MockHttpClient::envelope('core.not-found', ['kind' => 'article', 'name' => self::ARTICLE])));
        try {
            $this->client()->organization(self::ORG)->articles->get(self::ARTICLE);
            self::fail('no exception');
        } catch (CoreNotFoundException $e) {
            self::assertSame('article', $e->context()->kind);
        }
        $this->mock->on(static fn (): ResponseInterface => new Response(418, [], 'I am a teapot'));
        try {
            $this->client()->me->get();
            self::fail('no exception');
        } catch (\Myle\Exception\ApiException $e) {
            self::assertSame(\Myle\Exception\ApiException::class, $e::class);
            self::assertSame('', $e->errorCode);
            self::assertSame('I am a teapot', $e->getMessage());
        }
    }

    // -- headers, versions, deprecation, the key

    public function testHeaders(): void
    {
        $this->client(['apiVersion' => '2027-03-01', 'acceptLanguage' => 'fr'])->me->get();
        $r = $this->mock->received[0];
        self::assertSame('2027-03-01', $r->getHeaderLine('Myle-API-Version'));
        self::assertSame('fr', $r->getHeaderLine('Accept-Language'));
        self::assertSame('Bearer test-key', $r->getHeaderLine('Authorization'));
        self::assertSame('sdk-php/' . \Myle\Version::VERSION, $r->getHeaderLine('Myle-Client'));
        $client = $this->client();
        self::assertSame(Fixtures::apiVersion(), $client->apiVersion());
        $client->me->get(options: new RequestOptions(headers: ['traceparent' => '00-abc-def-01'], acceptLanguage: 'en'));
        self::assertSame('en', $this->mock->received[1]->getHeaderLine('Accept-Language'));
        self::assertSame('00-abc-def-01', $this->mock->received[1]->getHeaderLine('traceparent'));
        self::assertSame(Fixtures::apiVersion(), $this->mock->received[1]->getHeaderLine('Myle-API-Version'));
        self::assertFalse($this->client()->me->get()->lastResponse()?->idempotentReplayed);
        self::assertFalse($this->mock->last()->hasHeader('Accept-Language'));
    }

    public function testAMalformedApiVersionIsRefused(): void
    {
        $this->expectException(MyleException::class);
        $this->client(['apiVersion' => 'latest']);
    }

    public function testDeprecationIsNoticedOncePerOperationAndClient(): void
    {
        $headers = [
            'Deprecation' => '@1772323200',
            'Sunset' => 'Tue, 01 Sep 2027 00:00:00 GMT',
            'Link' => '<https://developers.myleapp.fr/changelog/2027-03-01>; rel="deprecation"',
        ];
        $this->mock->on(static fn (RequestInterface $r): ResponseInterface => MockHttpClient::json(200, $r->getUri()->getPath() === '/me' ? self::example('getMe') : self::article(1), $headers));
        $notices = [];
        $client = $this->client(['onDeprecation' => static function (DeprecationNotice $n) use (&$notices): void {
            $notices[] = $n;
        }]);
        $client->me->get();
        $client->me->get();
        $client->organization(self::ORG)->articles->get(self::ARTICLE);
        self::assertCount(2, $notices);
        self::assertEquals(new DeprecationNotice(
            operationId: 'getMe',
            method: 'GET',
            path: '/me',
            apiVersion: Fixtures::apiVersion(),
            deprecation: '@1772323200',
            sunset: 'Tue, 01 Sep 2027 00:00:00 GMT',
            link: 'https://developers.myleapp.fr/changelog/2027-03-01',
        ), $notices[0]);
        $this->client(['onDeprecation' => static function (DeprecationNotice $n) use (&$notices): void {
            $notices[] = $n;
        }])->me->get();
        self::assertCount(3, $notices, 'once per client');
    }

    public function testTheDefaultNoticeIsAnEUserDeprecated(): void
    {
        $this->mock->on(static fn (): ResponseInterface => MockHttpClient::json(200, self::example('getMe'), ['Deprecation' => '@1772323200']));
        $raised = [];
        set_error_handler(static function (int $level, string $message) use (&$raised): bool {
            $raised[] = [$level, $message];

            return true;
        });
        try {
            $client = $this->client(['onDeprecation' => NotGiven::Value]);
            $client->me->get();
            $client->me->get();
        } finally {
            restore_error_handler();
        }
        self::assertCount(1, $raised);
        self::assertSame(E_USER_DEPRECATED, $raised[0][0]);
        self::assertStringContainsString('getMe', $raised[0][1]);
        self::assertSame([], $this->silentCall());
    }

    /** @return list<string> What a client with `onDeprecation: null` raises. */
    private function silentCall(): array
    {
        $raised = [];
        set_error_handler(static function (int $level, string $message) use (&$raised): bool {
            $raised[] = $message;

            return true;
        });
        try {
            $this->client(['onDeprecation' => null])->me->get();
        } finally {
            restore_error_handler();
        }

        return $raised;
    }

    public function testTheKeyComesFromTheEnvironmentAndPublicOperationsNeedNone(): void
    {
        putenv('MYLE_API_KEY=from-env');
        try {
            $this->client(['apiKey' => null])->me->get();
            self::assertSame('Bearer from-env', $this->mock->received[0]->getHeaderLine('Authorization'));
        } finally {
            putenv('MYLE_API_KEY');
        }
        $anonymous = $this->client(['apiKey' => null]);
        try {
            $anonymous->me->get();
            self::fail('no exception');
        } catch (MyleException $e) {
            self::assertStringContainsString('No API key', $e->getMessage());
        }
        self::assertCount(1, $this->mock->received, 'refused before sending');
        self::assertNotEmpty($anonymous->rights->list()->firstPage()->data);
        self::assertFalse($this->mock->last()->hasHeader('Authorization'));
    }

    public function testTheBaseUrlComesFromTheEnvironment(): void
    {
        putenv('MYLE_BASE_URL=https://other.myle.test/');
        try {
            $this->client(['baseUrl' => null])->me->get();
        } finally {
            putenv('MYLE_BASE_URL');
        }
        self::assertSame('https://other.myle.test/me', (string) $this->mock->received[0]->getUri());
    }

    // -- connections and timeouts

    public function testATimeoutThrowsAfterTheRetries(): void
    {
        $this->mock->on(static fn (RequestInterface $r): ResponseInterface => throw new NetworkError($r, 'Operation timed out after 60000 milliseconds'));
        try {
            $this->client(['maxRetries' => 1])->me->get();
            self::fail('no exception');
        } catch (TimeoutException $e) {
            self::assertInstanceOf(NetworkError::class, $e->getPrevious());
        }
        self::assertCount(2, $this->mock->received);
        self::assertCount(1, $this->slept);
    }

    public function testAGuzzleTimeoutIsATimeoutException(): void
    {
        $this->mock->on(static fn (RequestInterface $r): ResponseInterface => throw new ConnectException('cURL error 28: Operation timed out after 1001 milliseconds with 0 bytes received', $r, null, ['errno' => 28]));
        $this->expectException(TimeoutException::class);
        $this->client(['maxRetries' => 0])->me->get();
    }

    public function testARefusedConnection(): void
    {
        $this->mock->on(static fn (RequestInterface $r): ResponseInterface => throw new NetworkError($r, 'Connection refused'));
        try {
            $this->client(['maxRetries' => 0])->me->get();
            self::fail('no exception');
        } catch (ConnectionException $e) {
            self::assertNotInstanceOf(TimeoutException::class, $e);
        }
    }

    public function testAWriteWithoutKeyIsNotRetriedOnANetworkError(): void
    {
        $this->mock->on(static fn (RequestInterface $r): ResponseInterface => throw new NetworkError($r, 'Connection reset by peer'));
        $this->expectException(ConnectionException::class);
        try {
            $this->client(['maxRetries' => 2])->organization(self::ORG)->articles->update(self::ARTICLE, name: 'x');
        } finally {
            self::assertCount(1, $this->mock->received);
        }
    }

    public function testABodyCutShortIsAConnectionExceptionRetriedWhenSafe(): void
    {
        $this->mock->on(static fn (RequestInterface $r, int $a): ?ResponseInterface => $a === 1 ? new Response(200, [], new BrokenStream()) : null);
        self::assertSame('user', $this->client(['maxRetries' => 1])->me->get()->object);
        self::assertCount(2, $this->mock->received);
        $this->mock->on(static fn (): ResponseInterface => new Response(200, [], new BrokenStream()));
        $this->expectException(ConnectionException::class);
        $this->client(['maxRetries' => 0])->me->get();
    }

    public function testTheBuiltClientCarriesTheTimeout(): void
    {
        $client = HttpClients::create(2.5);
        self::assertInstanceOf(\GuzzleHttp\Client::class, $client);
        $config = (new \ReflectionProperty(\GuzzleHttp\Client::class, 'config'))->getValue($client);
        self::assertIsArray($config);
        self::assertSame(2.5, $config['timeout']);
        self::assertSame(2.5, $config['connect_timeout']);
        $unbounded = (new \ReflectionProperty(\GuzzleHttp\Client::class, 'config'))->getValue(HttpClients::create(INF));
        self::assertIsArray($unbounded);
        self::assertArrayNotHasKey('timeout', $unbounded);
    }

    public function testWithoutFactoriesThePsr17OnesAreDiscovered(): void
    {
        $client = new Client(apiKey: 'k', baseUrl: Fixtures::BASE_URL, onDeprecation: null, httpClient: $this->mock);
        self::assertSame('user', $client->me->get()->object);
        self::assertSame(Fixtures::BASE_URL . '/me', (string) $this->mock->received[0]->getUri());
    }

    // -- files

    private const INVOICE = 'invoice_0193a7c2-5b1e-7c3d-9f40-1a2b3c4d5e6f';
    private const INVOICE_PATH = '/organizations/' . self::ORG . '/invoices/' . self::INVOICE;

    /** The PDF of the fixtures: bytes that are not UTF-8. */
    private static function pdf(): string
    {
        foreach (Fixtures::files() as $file) {
            if ($file['id'] === 'getInvoicePdf') {
                return Fixtures::fileBytes($file);
            }
        }
        throw new \LogicException('no getInvoicePdf fixture');
    }

    /** Answers the invoice's path with the PDF and `$disposition` (none when null). */
    private function servePdf(?string $disposition): void
    {
        $pdf = self::pdf();
        $this->mock->on(static function (RequestInterface $r) use ($pdf, $disposition): ?ResponseInterface {
            if ($r->getUri()->getPath() !== self::INVOICE_PATH || $r->getHeaderLine('Accept') !== 'application/pdf') {
                return null;
            }
            $headers = ['Content-Type' => 'application/pdf'] + ($disposition === null ? [] : ['Content-Disposition' => $disposition]);

            return new Response(200, $headers, $pdf);
        });
    }

    public function testDownloadPdfSendsAcceptAndTheFormatAndKeepsTheBytes(): void
    {
        $pdf = self::pdf();
        self::assertStringContainsString("\xe2\xe3\xcf\xd3", $pdf, 'the fixture holds bytes that are not UTF-8');
        self::assertFalse(mb_check_encoding($pdf, 'UTF-8'));

        $file = $this->client()->organization(self::ORG)->invoices->downloadPdf(self::INVOICE, format: 'facturx');

        $request = $this->mock->last();
        self::assertSame('GET', $request->getMethod());
        self::assertSame(self::INVOICE_PATH, $request->getUri()->getPath());
        self::assertSame('application/pdf', $request->getHeaderLine('Accept'));
        self::assertSame('format=facturx', $request->getUri()->getQuery());
        self::assertInstanceOf(FileDownload::class, $file);
        self::assertSame($pdf, $file->data);
        self::assertSame(strlen($pdf), strlen($file->data));
        self::assertSame('application/pdf', $file->contentType);
        self::assertSame('invoice-0001.pdf', $file->filename);
        self::assertSame(200, $file->lastResponse->status);
        self::assertSame(Fixtures::requestId(), $file->lastResponse->requestId);
    }

    public function testTheJsonGetSendsAcceptJsonAndNoFormat(): void
    {
        $invoice = $this->client()->organization(self::ORG)->invoices->get(self::INVOICE);
        self::assertSame('invoice', $invoice->object);
        $request = $this->mock->last();
        self::assertSame('application/json', $request->getHeaderLine('Accept'));
        self::assertSame('', $request->getUri()->getQuery());
        $parameters = array_map(
            static fn (\ReflectionParameter $p): string => $p->getName(),
            (new \ReflectionMethod(\Myle\Resource\Invoices::class, 'get'))->getParameters(),
        );
        self::assertNotContains('format', $parameters);
    }

    /** @return iterable<string, array{string|null, string|null}> */
    public static function dispositions(): iterable
    {
        yield 'filename* first, percent-decoded' => ["inline; filename=\"F.pdf\"; filename*=UTF-8''Facture%20%C3%A9t%C3%A9.pdf", 'Facture été.pdf'];
        yield 'path traversal' => ['attachment; filename="../../etc/passwd"', 'passwd'];
        yield 'a bare token' => ['attachment; filename=plain.pdf', 'plain.pdf'];
        yield 'a quoted name with escapes' => ['attachment; filename="a \"b\".pdf"', 'a "b".pdf'];
        yield 'a Windows path' => ['attachment; filename="C:\\\\tmp\\\\x.pdf"', 'x.pdf'];
        yield 'dot dot' => ['attachment; filename=".."', null];
        yield 'no name' => ['inline', null];
        yield 'no header' => [null, null];
    }

    #[\PHPUnit\Framework\Attributes\DataProvider('dispositions')]
    public function testTheFileName(?string $disposition, ?string $expected): void
    {
        self::assertSame($expected, FileDownload::filenameOf($disposition));
        $this->servePdf($disposition);
        self::assertSame($expected, $this->client()->organization(self::ORG)->invoices->downloadPdf(self::INVOICE)->filename);
    }

    public function testADownloadIsRetriedAfterA429(): void
    {
        $pdf = self::pdf();
        $this->mock->on(static fn (RequestInterface $r, int $a): ?ResponseInterface => $a === 1
            ? MockHttpClient::json(429, MockHttpClient::envelope('core.rate-limited', ['policy' => 'read']), ['Retry-After' => '1'])
            : null);
        $file = $this->client()->organization(self::ORG)->invoices->downloadPdf(self::INVOICE);
        self::assertCount(2, $this->mock->received);
        self::assertSame([1.0], $this->slept);
        self::assertSame($pdf, $file->data);
    }

    public function testADownloadErrorIsJsonThrownAsItsClass(): void
    {
        $this->mock->on(static fn (): ResponseInterface => MockHttpClient::json(404, MockHttpClient::envelope('core.not-found')));
        $this->expectException(CoreNotFoundException::class);
        $this->client()->organization(self::ORG)->invoices->downloadPdf(self::INVOICE);
    }

    public function testSaveWritesTheExactBytes(): void
    {
        $file = $this->client()->organization(self::ORG)->invoices->downloadPdf(self::INVOICE);
        $dir = sys_get_temp_dir() . '/myle-php-' . bin2hex(random_bytes(4));
        self::assertTrue(mkdir($dir));
        try {
            $path = $dir . '/' . ($file->filename ?? 'invoice.pdf');
            self::assertSame($path, $file->save($path));
            self::assertSame(self::pdf(), file_get_contents($path));
            $this->expectException(MyleException::class);
            $file->save($dir . '/missing/dir/x.pdf');
        } finally {
            @unlink($dir . '/invoice-0001.pdf');
            @rmdir($dir);
        }
    }
}
