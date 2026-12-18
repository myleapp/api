<?php

declare(strict_types=1);

namespace Myle\Tests;

use Myle\Core\ErrorFactory;
use Myle\Exception\ApiException;
use Myle\Exception\ErrorClasses;
use Myle\FileDownload;
use Myle\FileUpload;
use Myle\MyleObject;
use Myle\Page;
use Myle\Paginator;
use Myle\Tests\Support\Fixtures;
use Myle\Tests\Support\MockHttpClient;
use Myle\Tests\Support\TestCase;
use PHPUnit\Framework\Attributes\DataProvider;

/**
 * Every operation of the document, called through the SDK against the mock: the request it sends and what it makes
 * of the answer; every error code it declares, thrown as its class; every file method (`downloadPdf`) the same way.
 */
final class OperationsTest extends TestCase
{
    /** @return iterable<string, array{array<string, mixed>}> */
    public static function operations(): iterable
    {
        foreach (Fixtures::operations() as $op) {
            yield Fixtures::string($op['id']) => [$op];
        }
    }

    /** @return iterable<string, array{array<string, mixed>}> */
    public static function files(): iterable
    {
        foreach (Fixtures::files() as $file) {
            yield Fixtures::string($file['id']) => [$file];
        }
    }

    /** The fixture's call, made: answers what the method returned (a list's first page). */
    /** @param array<string, mixed> $op */
    private function call(array $op): mixed
    {
        $call = Fixtures::map($op['call']);
        $params = Fixtures::map($call['params']);
        if (isset($op['upload'])) {
            // The file is the fixture's bytes; the other members are its text fields.
            $upload = Fixtures::map($op['upload']);
            $params = [Fixtures::string($upload['fileField']) => FileUpload::fromContents(UploadTest::bytes($upload))]
                + Fixtures::map($upload['fields']);
        }
        $result = self::invoke(
            self::resourceOf($this->client(['maxRetries' => 0]), $op),
            Fixtures::string($call['method']),
            Fixtures::list($call['ids']),
            $params,
        );
        if ($call['kind'] === 'list') {
            self::assertInstanceOf(Paginator::class, $result);

            return $result->firstPage();
        }

        return $result;
    }

    /** @param array<string, mixed> $op */
    #[DataProvider('operations')]
    public function testEveryOperationSendsItsRequestAndParsesItsAnswer(array $op): void
    {
        $result = $this->call($op);

        self::assertCount(1, $this->mock->received);
        $request = $this->mock->received[0];
        self::assertSame($op['method'], $request->getMethod());
        self::assertSame(Fixtures::concretePath($op), $request->getUri()->getPath());
        self::assertSame('Bearer test-key', $request->getHeaderLine('Authorization'));
        self::assertSame(Fixtures::apiVersion(), $request->getHeaderLine('Myle-API-Version'));
        self::assertStringStartsWith('sdk-php/', $request->getHeaderLine('Myle-Client'));
        self::assertSame('application/json', $request->getHeaderLine('Accept'));
        if (isset($op['upload'])) {
            UploadTest::assertUpload($request, Fixtures::map($op['upload']));
            self::assertNotSame('', $request->getHeaderLine('Idempotency-Key'));
        } else {
            // Objects as stdClass on both sides: an empty body must be `{}`, not `[]`.
            self::assertEquals(Fixtures::bodyAsObjects(Fixtures::string($op['id'])), $this->mock->body(0));
            if (Fixtures::string($op['method']) === 'PATCH' && $this->mock->body(0) !== null) {
                self::assertSame('application/merge-patch+json', $request->getHeaderLine('Content-Type'));
            }
        }

        $success = Fixtures::map($op['success']);
        $kind = Fixtures::map($op['call'])['kind'];
        if ($kind === 'single') {
            self::assertInstanceOf(MyleObject::class, $result);
            self::assertEquals($success['body'], $result->toArray());
            self::assertSame(Fixtures::map($success['headers'])['ETag'] ?? null, $result->etag());
            self::assertSame(Fixtures::requestId(), $result->lastResponse()?->requestId);
        } elseif ($kind === 'list') {
            self::assertInstanceOf(Page::class, $result);
            $items = array_map(static fn (mixed $x): mixed => $x instanceof MyleObject ? $x->toArray() : $x, $result->data);
            self::assertEquals(Fixtures::map($success['body'])['data'], $items);
        } else {
            self::assertNull($result);
        }
    }

    /** @param array<string, mixed> $op */
    #[DataProvider('operations')]
    public function testEveryDeclaredErrorIsThrownAsItsClass(array $op): void
    {
        self::assertNotEmpty($op['errors']);
        foreach (Fixtures::list($op['errors']) as $error) {
            $error = Fixtures::map($error);
            $body = Fixtures::map($error['body']);
            $this->mock->on(static fn (): mixed => MockHttpClient::json(Fixtures::int($error['status']), $body));
            $code = Fixtures::string($error['code']);
            try {
                $this->call($op);
                self::fail(Fixtures::string($op['id']) . ": {$code} was not thrown");
            } catch (ApiException $e) {
                $expected = ErrorClasses::BY_CODE[$code];
                self::assertSame($expected, $e::class, Fixtures::string($op['id']) . ": {$code}");
                self::assertSame(self::phpName(Fixtures::string($error['class']), $code), (new \ReflectionClass($expected))->getShortName());
                self::assertSame($error['status'], $e->status);
                self::assertSame($error['status'], $e->getCode());
                self::assertSame($code, $e->errorCode);
                self::assertEquals($body['context'], $e->rawContext);
                self::assertSame($body['error'], $e->getMessage());
                self::assertSame($body['request_id'], $e->requestId);
                $context = $e->context();
                if ($context instanceof MyleObject) {
                    self::assertEquals($body['context'], $context->toArray());
                } else {
                    self::assertSame([], $context);
                }
            }
        }
    }

    public function testEveryErrorCodeHasItsClassExtendingItsStatusClass(): void
    {
        $classes = Fixtures::map(Fixtures::all()['errorClasses']);
        self::assertSame(array_keys($classes), array_keys(ErrorClasses::BY_CODE));
        foreach ($classes as $code => $irName) {
            $class = ErrorClasses::BY_CODE[$code];
            self::assertSame(self::phpName(Fixtures::string($irName), $code), (new \ReflectionClass($class))->getShortName());
            self::assertSame($code, $class::CODE);
            $status = $class::STATUS;
            // A status without a class of its own (410) extends ApiException.
            $parent = is_int($status) ? (ErrorFactory::STATUS_CLASSES[$status] ?? ApiException::class) : ApiException::class;
            self::assertSame($parent, get_parent_class($class), "{$class} extends {$parent} directly");
        }
    }

    /** @param array<string, mixed> $file */
    private function download(array $file): FileDownload
    {
        $call = Fixtures::map($file['call']);
        $result = self::invoke(
            self::resourceOf($this->client(['maxRetries' => 0]), $file),
            Fixtures::string($call['method']),
            Fixtures::list($call['ids']),
            Fixtures::map($call['params']),
        );
        self::assertInstanceOf(FileDownload::class, $result);

        return $result;
    }

    /** @param array<string, mixed> $file */
    #[DataProvider('files')]
    public function testEveryFileMethodSendsItsRequestAndKeepsTheBytes(array $file): void
    {
        self::assertSame('file', Fixtures::map($file['call'])['kind']);
        $result = $this->download($file);

        self::assertCount(1, $this->mock->received);
        $request = $this->mock->received[0];
        $requestFixture = Fixtures::map($file['request']);
        self::assertSame($file['method'], $request->getMethod());
        self::assertSame(Fixtures::concretePath($file), $request->getUri()->getPath());
        self::assertSame($file['accept'], $request->getHeaderLine('Accept'));
        self::assertSame('Bearer test-key', $request->getHeaderLine('Authorization'));
        self::assertSame(Fixtures::apiVersion(), $request->getHeaderLine('Myle-API-Version'));
        self::assertFalse($request->hasHeader('Idempotency-Key'));
        self::assertFalse($request->hasHeader('If-Match'));
        $query = [];
        foreach (array_keys(Fixtures::map($requestFixture['query'])) as $name) {
            $query[$name] = implode(',', MockHttpClient::queryValues($request, $name));
        }
        self::assertEquals(Fixtures::map($requestFixture['query']), $query);
        parse_str($request->getUri()->getQuery(), $sent);
        self::assertSame(array_keys(Fixtures::map($requestFixture['query'])), array_keys($sent));

        $success = Fixtures::map($file['success']);
        $headers = Fixtures::map($success['headers']);
        self::assertSame(Fixtures::fileBytes($file), $result->data, 'the bytes, byte for byte');
        self::assertSame($headers['Content-Type'], $result->contentType);
        self::assertSame($file['filename'], $result->filename);
        self::assertSame($success['status'], $result->lastResponse->status);
        self::assertSame(Fixtures::requestId(), $result->lastResponse->requestId);
    }

    /** @param array<string, mixed> $file */
    #[DataProvider('files')]
    public function testEveryFileMethodThrowsItsDeclaredErrorsAsTheirClass(array $file): void
    {
        self::assertNotEmpty($file['errors']);
        foreach (Fixtures::list($file['errors']) as $error) {
            $error = Fixtures::map($error);
            $body = Fixtures::map($error['body']);
            $this->mock->on(static fn (): mixed => MockHttpClient::json(Fixtures::int($error['status']), $body));
            $code = Fixtures::string($error['code']);
            try {
                $this->download($file);
                self::fail(Fixtures::string($file['id']) . ": {$code} was not thrown");
            } catch (ApiException $e) {
                self::assertSame(ErrorClasses::BY_CODE[$code], $e::class, Fixtures::string($file['id']) . ": {$code}");
                self::assertSame($error['status'], $e->status);
                self::assertSame($code, $e->errorCode);
                self::assertSame($body['request_id'], $e->requestId);
            }
        }
    }

    /** The IR's class name (`CoreNotFoundError`) as this SDK spells it (`CoreNotFoundException`). */
    private static function phpName(string $irName, string $code): string
    {
        $segments = explode('.', $code);
        $last = (string) end($segments);

        return str_ends_with($last, 'error') ? $irName . 'Exception' : substr($irName, 0, -strlen('Error')) . 'Exception';
    }
}
