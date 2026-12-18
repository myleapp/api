package fr.myleapp.myle

import scala.concurrent.{Await, Future}
import scala.concurrent.ExecutionContext.Implicits.global
import scala.concurrent.duration._

import io.circe.{Json, JsonObject}

/** Every operation of the document, called through the SDK (sync and Future) against the mock: the request it sends
  * and what it makes of the answer; every error code the operation declares, thrown as its class; the class tree;
  * the file methods (the invoice PDF).
  */
class OperationsSuite extends munit.FunSuite {
  import Fixtures._

  private val mock = new MockApi
  override def afterAll(): Unit = mock.stop()
  override def beforeEach(context: BeforeEach): Unit = mock.reset()

  private def config = MyleConfig(apiKey = Some("test-key"), baseUrl = Some(mock.url), maxRetries = 0, onDeprecation = None)
  private def sync() = MyleClient(config)
  private def future() = MyleClient.future(config)
  private def await[A](f: Future[A]): A = Await.result(f, 30.seconds)

  private def checkRequest(op: JsonObject): Unit = {
    val id = str(op, "id")
    assertEquals(mock.requests.size, 1, id)
    val r = mock.requests.head
    assertEquals(r.method, str(op, "method"), id)
    assertEquals(r.path, concretePath(op), id)
    assertEquals(r.header("authorization"), Some("Bearer test-key"), id)
    assertEquals(r.header("myle-api-version"), Some(apiVersion), id)
    assert(r.header("myle-client").exists(_.startsWith("sdk-scala/")), id)
    val expected = at(op, "request", "body").filterNot(_.isNull)
    if (at(op, "upload").isDefined) {
      UploadSuite.assertUpload(r, op)
      assert(r.header("idempotency-key").isDefined, id)
    } else {
      assertEquals(r.json, expected, id)
      if (expected.isDefined) assert(r.header("content-type").isDefined, id)
    }
  }

  private def checkResult(op: JsonObject, result: Any): Unit = {
    val id = str(op, "id")
    str(op, "call", "kind") match {
      case "single" =>
        val o = result.asInstanceOf[MyleObject]
        assertEquals(o.raw, at(op, "success", "body").get, id)
        assertEquals(o.etag, at(op, "success", "headers", "ETag").flatMap(_.asString), id)
        assertEquals(o.lastResponse.flatMap(_.requestId), Some(requestId), id)
      case "list" =>
        val data = result match {
          case p: Page[_]       => p.data
          case p: FuturePage[_] => p.data
          case other            => fail(s"$id: not a page: $other")
        }
        val json = data.map {
          case o: MyleObject => o.raw
          case s: String     => Json.fromString(s)
          case other         => fail(s"$id: unexpected item $other")
        }
        assertEquals(Json.arr(json: _*), at(op, "success", "body", "data").get, id)
      case _ => assertEquals(result, (), id)
    }
  }

  test("the call table covers every operation of the fixtures") {
    val ids = operations.map(str(_, "id")).toSet
    assertEquals(FixtureCalls.sync.keySet, ids)
    assertEquals(FixtureCalls.future.keySet, ids)
  }

  for (op <- operations) {
    val id = str(op, "id")

    test(s"$id: request and parsing (sync)") {
      val result = FixtureCalls.sync(id)(sync())
      checkRequest(op)
      checkResult(op, result)
    }

    test(s"$id: request and parsing (Future)") {
      val result = await(FixtureCalls.future(id)(future()))
      checkRequest(op)
      checkResult(op, result)
    }

    test(s"$id: every declared error is thrown as its class") {
      val errors = at(op, "errors").flatMap(_.asArray).get.flatMap(_.asObject)
      for (error <- errors) {
        val status = at(error, "status").flatMap(_.asNumber).flatMap(_.toInt).get
        val body = at(error, "body").get
        mock.on((_, _) => Some(Answer(status, body = Some(body))))
        val e = intercept[MyleApiError](FixtureCalls.sync(id)(sync()))
        val code = str(error, "code")
        assertEquals(e.getClass.getSimpleName, str(error, "class"), s"$id: $code")
        assertEquals(e.status, status)
        assertEquals(e.code, code)
        assertEquals(e.rawContext, at(error, "body", "context").get)
        assertEquals(e.message, str(error, "body", "error"))
        assertEquals(e.requestId, Some(str(error, "body", "request_id")))
        e.context match {
          case typed: MyleObject => assertEquals(typed.raw, at(error, "body", "context").get, s"$id: $code")
          case raw: Json         => assertEquals(raw, at(error, "body", "context").get, s"$id: $code")
          case other             => fail(s"$id: $code: context $other")
        }
        val failed = intercept[MyleApiError](await(FixtureCalls.future(id)(future())))
        assertEquals(failed.getClass.getName, e.getClass.getName)
      }
    }
  }

  private val statusClasses = Map(
    400 -> "BadRequestError", 401 -> "AuthenticationError", 402 -> "PaymentRequiredError",
    403 -> "PermissionDeniedError", 404 -> "NotFoundError", 405 -> "MethodNotAllowedError",
    406 -> "NotAcceptableError", 409 -> "ConflictError", 412 -> "PreconditionFailedError",
    413 -> "PayloadTooLargeError", 415 -> "UnsupportedMediaTypeError", 422 -> "UnprocessableEntityError",
    429 -> "RateLimitError", 500 -> "InternalServerError", 502 -> "BadGatewayError", 503 -> "ServiceUnavailableError"
  )

  test("every error code has its class, extending its status class, under MyleApiError") {
    // A code only a file method declares (the FEC's accounting.ledger.incomplete) is declared all the same.
    val declared = (operations ++ files).flatMap(op => at(op, "errors").flatMap(_.asArray).get.flatMap(_.asObject))
    assertEquals(MyleApiError.knownCodes, errorClasses)
    for ((code, name) <- errorClasses) {
      val cls = Class.forName(s"fr.myleapp.myle.$name")
      assert(classOf[MyleApiError].isAssignableFrom(cls), name)
      assert(java.lang.reflect.Modifier.isFinal(cls.getModifiers), name)
      val status = declared.find(e => str(e, "code") == code).flatMap(e => at(e, "status")).flatMap(_.asNumber).flatMap(_.toInt)
      val parent = status.flatMap(statusClasses.get).getOrElse("MyleApiError")
      assertEquals(cls.getSuperclass.getSimpleName, parent, name)
      val companion = Class.forName(s"fr.myleapp.myle.$name$$")
      val module = companion.getField("MODULE$").get(null)
      assertEquals(companion.getMethod("Code").invoke(module), code)
    }
    assert(classOf[MyleError].isAssignableFrom(classOf[MyleApiError]))
    assert(classOf[MyleConnectionError].isAssignableFrom(classOf[MyleTimeoutError]))
    assert(classOf[InternalServerError].isAssignableFrom(classOf[BadGatewayError]))
  }

  test("the fixtures have file methods (the invoice PDF), every one in the call table") {
    assert(files.nonEmpty)
    assertEquals(FixtureCalls.files.keySet, files.map(str(_, "id")).toSet)
    assertEquals(FixtureCalls.futureFiles.keySet, files.map(str(_, "id")).toSet)
  }

  for (file <- files) {
    val id = str(file, "id")

    def check(result: FileDownload): Unit = {
      assertEquals(mock.requests.size, 1, id)
      val r = mock.requests.head
      assertEquals(r.method, str(file, "method"), id)
      assertEquals(r.path, concretePath(file), id)
      assertEquals(r.header("accept"), Some(str(file, "accept")), id)
      assertEquals(r.header("authorization"), Some("Bearer test-key"), id)
      assertEquals(r.header("myle-api-version"), Some(apiVersion), id)
      assertEquals(r.header("idempotency-key"), None, id)
      assertEquals(r.header("if-match"), None, id)
      val query = at(file, "request", "query").flatMap(_.as[Map[String, String]].toOption).getOrElse(Map.empty)
      assertEquals(r.query.toMap, query, id)
      assert(java.util.Arrays.equals(result.data, fileBytes(file)), id)
      assertEquals(result.contentType, str(file, "success", "headers", "Content-Type"), id)
      assertEquals(result.filename, at(file, "filename").flatMap(_.asString), id)
      assertEquals(result.requestId, Some(requestId), id)
      assertEquals(result.lastResponse.status, at(file, "success", "status").flatMap(_.asNumber).flatMap(_.toInt).get, id)
    }

    test(s"$id: request, bytes, type and name (sync)") {
      check(FixtureCalls.files(id)(sync()))
    }

    test(s"$id: request, bytes, type and name (Future)") {
      check(await(FixtureCalls.futureFiles(id)(future())))
    }

    test(s"$id: every declared error is thrown as its class") {
      val errors = at(file, "errors").flatMap(_.asArray).get.flatMap(_.asObject)
      assert(errors.nonEmpty, id)
      for (error <- errors) {
        val status = at(error, "status").flatMap(_.asNumber).flatMap(_.toInt).get
        mock.on((_, _) => Some(Answer(status, body = at(error, "body"))))
        val code = str(error, "code")
        val e = intercept[MyleApiError](FixtureCalls.files(id)(sync()))
        assertEquals(e.getClass.getSimpleName, str(error, "class"), s"$id: $code")
        assertEquals(e.status, status)
        assertEquals(e.code, code)
        assertEquals(e.requestId, Some(str(error, "body", "request_id")))
        val failed = intercept[MyleApiError](await(FixtureCalls.futureFiles(id)(future())))
        assertEquals(failed.getClass.getName, e.getClass.getName)
      }
    }
  }
}
