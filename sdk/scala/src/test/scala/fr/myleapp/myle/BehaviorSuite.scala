package fr.myleapp.myle

import java.time.{ZoneOffset, ZonedDateTime}
import java.time.format.DateTimeFormatter

import scala.collection.mutable.ListBuffer
import scala.concurrent.{Await, Future}
import scala.concurrent.ExecutionContext.Implicits.global
import scala.concurrent.duration._

import io.circe.Json

import fr.myleapp.myle.models.{
  CreateProduct,
  GetInvoicePdfParams,
  InvoiceFormat,
  InitialStock,
  InitialStockLot,
  ListProductsParams,
  Money,
  ProductStatus,
  UpdateProduct
}

/** The client's behavior: pagination, retries, idempotency keys, Retry-After, If-Match, merge patches, deprecation
  * notices, headers, the API key, timeouts and tolerance of what this SDK does not know. Against the local mock.
  */
class BehaviorSuite extends munit.FunSuite {
  import Fixtures._

  private val mock = new MockApi
  override def afterAll(): Unit = mock.stop()
  override def beforeEach(context: BeforeEach): Unit = mock.reset()

  private val Org = "organization_0193a7c2-5b1e-7c3d-9f40-1a2b3c4d5e6f"
  private val ProductId = "product_0193a7c2-5b1e-7c3d-9f40-1a2b3c4d5e6f"
  private val ProductPath = s"/organizations/$Org/products/$ProductId"
  private val ListPath = s"/organizations/$Org/products"

  private def product(n: Int): Json =
    successBody("getProduct").mapObject(_.add("id", Json.fromString(s"product_$n")).add("name", Json.fromString(s"P$n")))

  private def config(maxRetries: Int = 2) =
    MyleConfig(apiKey = Some("test-key"), baseUrl = Some(mock.url), maxRetries = maxRetries, onDeprecation = None)
  private def client(c: MyleConfig = config()) = MyleClient(c)
  private def await[A](f: Future[A]): A = Await.result(f, 30.seconds)
  private def org(c: MyleConfig = config()) = client(c).organization(Org)
  private val createBody = CreateProduct(number = "A1", name = "Foin", vatRate = "5.5")

  // -- pagination

  private val pages = Map(
    "" -> Json.obj("data" -> Json.arr(product(1), product(2)), "nextCursor" -> Json.fromString("c2")),
    "c2" -> Json.obj("data" -> Json.arr(product(3)), "nextCursor" -> Json.fromString("c3")),
    "c3" -> Json.obj("data" -> Json.arr(product(4)))
  )
  private def paged(): Unit =
    mock.on((r, _) => if (r.path == ListPath) Some(Answer(200, body = pages.get(r.param("cursor").getOrElse("")))) else None)

  test("iteration follows nextCursor until the last page, sending the filters each time") {
    paged()
    val names = org().products.list(ListProductsParams(status = List(ProductStatus.Active), tag = List("bio", "local"))).iterator.map(_.name).toList
    assertEquals(names, List("P1", "P2", "P3", "P4"))
    assertEquals(mock.requests.map(_.param("cursor")), List(None, Some("c2"), Some("c3")))
    for (r <- mock.requests) {
      assertEquals(r.params("status"), List("ACTIVE"))
      assertEquals(r.params("tag"), List("bio", "local"))
    }
    val seen = ListBuffer.empty[String]
    for (p <- org().products.list()) seen += p.name
    assertEquals(seen.toList, names)
  }

  test("firstPage, nextPage, hasMore, toList(max)") {
    paged()
    val listing = org().products.list(ListProductsParams(limit = Some(2)))
    val first = listing.firstPage()
    assertEquals(first.data.size, 2)
    assert(first.hasMore)
    assertEquals(first.nextCursor, Some("c2"))
    assertEquals(mock.requests.head.param("limit"), Some("2"))
    val second = first.nextPage().get
    assertEquals(second.data.size, 1)
    val third = second.nextPage().get
    assert(!third.hasMore)
    assertEquals(third.nextPage(), None)
    assertEquals(listing.toList(max = 3).size, 3)
    assertEquals(listing.lazyList.take(4).toList.map(_.name), List("P1", "P2", "P3", "P4"))
  }

  test("a given cursor starts the listing there") {
    paged()
    assertEquals(org().products.list(ListProductsParams(cursor = Some("c2"))).toList().map(_.name), List("P3", "P4"))
    assertEquals(mock.requests.map(_.param("cursor")), List(Some("c2"), Some("c3")))
  }

  test("toList stops at max without fetching another page; nothing is fetched before asked") {
    paged()
    val listing = org().products.list()
    assertEquals(mock.requests.size, 0)
    assertEquals(listing.toList(max = 2).size, 2)
    assertEquals(mock.requests.size, 1)
    assertEquals(listing.toList(max = 0), Nil)
    assertEquals(mock.requests.size, 1)
  }

  test("a list without a cursor parameter is one page, whatever nextCursor says") {
    mock.on((_, _) => Some(Answer(200, body = Some(Json.obj("data" -> Json.arr(Json.fromString("a"), Json.fromString("b")), "nextCursor" -> Json.fromString("ignored"))))))
    assertEquals(org().products.listTags().toList(), List("a", "b"))
    assertEquals(mock.requests.size, 1)
  }

  test("Future client: page by page, foreach and toList(max)") {
    paged()
    val products = MyleClient.future(config()).organization(Org).products
    val first = await(products.list().firstPage())
    assert(first.hasMore)
    val second = await(first.nextPage()).get
    assertEquals(second.data.map(_.name), List("P3"))
    val seen = ListBuffer.empty[String]
    await(products.list().foreach(p => seen.synchronized(seen += p.name)))
    assertEquals(seen.toList, List("P1", "P2", "P3", "P4"))
    mock.requests.size
    paged()
    assertEquals(await(products.list().toList(max = 2)).map(_.name), List("P1", "P2"))
    assertEquals(mock.requests.size, 1)
    assertEquals(await(products.list().toList()).size, 4)
  }

  // -- idempotency and retries

  test("one Idempotency-Key per call, the same on its retries; a new call, a new key") {
    mock.on((r, a) => if (r.method == "POST" && a == 1) Some(Answer(503, body = Some(envelope("core.unavailable")))) else None)
    val created = org().products.create(createBody)
    assertEquals(created.`object`, "product")
    val keys = mock.requests.map(_.header("idempotency-key"))
    assertEquals(keys.size, 2)
    assert(keys.head.exists(_.matches("[0-9a-f-]{36}")), keys)
    assertEquals(keys.head, keys(1))
    assertEquals(mock.requests.head.json, Some(Json.obj("number" -> Json.fromString("A1"), "name" -> Json.fromString("Foin"), "vatRate" -> Json.fromString("5.5"))))
    mock.reset()
    org().products.create(createBody)
    assertNotEquals(mock.requests.head.header("idempotency-key"), keys.head)
  }

  test("a dropped connection is retried with the same key; the caller can choose the key") {
    mock.on((r, a) => if (r.method == "POST" && a == 1) Some(Drop) else None)
    org(config(maxRetries = 1)).products.create(createBody, idempotencyKey = Some("order-2026-0042"))
    assertEquals(mock.requests.map(_.header("idempotency-key")), List(Some("order-2026-0042"), Some("order-2026-0042")))
  }

  test("a replay is told by lastResponse.idempotentReplayed") {
    mock.on((r, _) => if (r.method == "POST") Some(Answer(201, Map("Myle-Idempotent-Replayed" -> "true", "ETag" -> "\"7\""), Some(product(9)))) else None)
    val created = org().products.create(createBody)
    assertEquals(created.lastResponse.map(_.idempotentReplayed), Some(true))
    assertEquals(created.etag, Some("\"7\""))
  }

  test("a write without an idempotency key is not retried on a 5xx") {
    mock.on((_, _) => Some(Answer(500, body = Some(envelope("core.internal-error")))))
    intercept[InternalServerError](org().products.update(ProductId, UpdateProduct(name = Patch("x"))))
    assertEquals(mock.requests.size, 1)
  }

  test("a GET is retried on a 5xx, then the error is thrown with its typed context") {
    mock.on((_, _) => Some(Answer(502, body = Some(envelope("core.bad-gateway", Json.obj("service" -> Json.fromString("einvoicing")))))))
    val e = intercept[CoreBadGatewayError](org(config(maxRetries = 1)).products.get(ProductId))
    assertEquals(e.code, "core.bad-gateway")
    assertEquals(e.context.service, "einvoicing")
    assertEquals(mock.requests.size, 2)
  }

  test("422 core.idempotency-key-reused is not retried") {
    mock.on((_, _) => Some(Answer(422, body = Some(envelope("core.idempotency-key-reused")))))
    intercept[CoreIdempotencyKeyReusedError](org().products.create(createBody))
    assertEquals(mock.requests.size, 1)
  }

  test("409 core.idempotency-key-in-use is retried after Retry-After, with the same key") {
    mock.on((_, a) => if (a == 1) Some(Answer(409, Map("Retry-After" -> "0"), Some(envelope("core.idempotency-key-in-use")))) else None)
    org().products.create(createBody)
    assertEquals(mock.requests.size, 2)
    assertEquals(mock.requests.head.header("idempotency-key"), mock.requests(1).header("idempotency-key"))
  }

  // -- 429 and Retry-After

  test("429: waits Retry-After seconds, then retries, even a write without an idempotency key") {
    mock.on((_, a) => if (a == 1) Some(Answer(429, Map("Retry-After" -> "1"), Some(envelope("core.rate-limited", Json.obj("policy" -> Json.fromString("write")))))) else None)
    val started = System.nanoTime()
    val updated = org().products.update(ProductId, UpdateProduct(name = Patch("x")))
    assert((System.nanoTime() - started) / 1000000 >= 950)
    assertEquals(updated.`object`, "product")
    assertEquals(mock.requests.size, 2)
  }

  test("429: Retry-After as an HTTP date") {
    val when = ZonedDateTime.now(ZoneOffset.UTC).plusSeconds(2).format(DateTimeFormatter.RFC_1123_DATE_TIME)
    mock.on((_, a) => if (a == 1) Some(Answer(429, Map("Retry-After" -> when), Some(envelope("core.rate-limited", Json.obj("policy" -> Json.fromString("read")))))) else None)
    val started = System.nanoTime()
    org().products.get(ProductId)
    assert((System.nanoTime() - started) / 1000000 >= 500)
    assertEquals(mock.requests.size, 2)
    assertEquals(Core.parseRetryAfter(Some("Wed, 21 Oct 2015 07:28:00 GMT")), Some(Duration.Zero))
    assertEquals(Core.parseRetryAfter(Some("2.5")), Some(2500.millis))
    assertEquals(Core.parseRetryAfter(Some("soon")), None)
  }

  test("when retries run out, the typed error carries retryAfter and the policy") {
    mock.on((_, _) => Some(Answer(429, Map("Retry-After" -> "0"), Some(envelope("core.rate-limited", Json.obj("policy" -> Json.fromString("read")))))))
    val e = intercept[CoreRateLimitedError](org().products.get(ProductId))
    assert(e.isInstanceOf[RateLimitError])
    assertEquals(e.context.policy, "read")
    assertEquals(e.retryAfter, Some(Duration.Zero))
    assertEquals(mock.requests.size, 3)
  }

  test("a Retry-After longer than a minute is not waited for (seconds or a date)") {
    mock.on((_, _) => Some(Answer(429, Map("Retry-After" -> "3600"), Some(envelope("core.rate-limited", Json.obj("policy" -> Json.fromString("read")))))))
    val e = intercept[CoreRateLimitedError](org().products.get(ProductId))
    assertEquals(e.retryAfter, Some(3600.seconds))
    assertEquals(mock.requests.size, 1)
    val later = ZonedDateTime.now(ZoneOffset.UTC).plusHours(2).format(DateTimeFormatter.RFC_1123_DATE_TIME)
    mock.on((_, _) => Some(Answer(429, Map("Retry-After" -> later), Some(envelope("core.rate-limited", Json.obj("policy" -> Json.fromString("read")))))))
    intercept[CoreRateLimitedError](org().products.get(ProductId))
    assertEquals(mock.requests.size, 1)
  }

  // -- ETag, If-Match, merge patches

  private val current = "\"2\""
  private def conditional(): Unit = mock.on { (r, _) =>
    if (r.path != ProductPath) None
    else if (r.method == "GET") Some(Answer(200, Map("ETag" -> current), Some(product(1))))
    else if (r.header("if-match").exists(_ != current)) Some(Answer(412, body = Some(envelope("core.precondition-failed"))))
    else if (r.method == "DELETE") Some(Answer(204))
    else Some(Answer(200, Map("ETag" -> "\"3\""), Some(product(1))))
  }

  test("every single resource carries its etag and lastResponse, outside its JSON") {
    conditional()
    val p = org().products.get(ProductId)
    assertEquals(p.etag, Some(current))
    assertEquals(p.lastResponse.map(_.status), Some(200))
    assertEquals(p.lastResponse.flatMap(_.requestId), Some(requestId))
    assert(p.raw.hcursor.downField("etag").failed)
    assertEquals(p.name, "P1")
    assertEquals(p.unitPrice, Some(Money(amount = "12.50", currency = "EUR")))
  }

  test("ifMatch takes the resource or its etag; a stale one throws CorePreconditionFailedError (412)") {
    conditional()
    val products = org().products
    val p = products.get(ProductId)
    val updated = products.update(ProductId, UpdateProduct(name = Patch("x")), ifMatch = IfMatch(p))
    assertEquals(mock.requests(1).header("if-match"), Some(current))
    assertEquals(mock.requests(1).header("content-type"), Some("application/merge-patch+json"))
    assertEquals(updated.etag, Some("\"3\""))
    val e = intercept[CorePreconditionFailedError](products.update(ProductId, UpdateProduct(name = Patch("y")), ifMatch = IfMatch("\"1\"")))
    assertEquals(e.status, 412)
    assert(e.isInstanceOf[PreconditionFailedError])
    intercept[CorePreconditionFailedError](products.delete(ProductId, ifMatch = IfMatch("\"1\"")))
    products.delete(ProductId, ifMatch = IfMatch(current))
    products.delete(ProductId)
    assertEquals(mock.requests.last.header("if-match"), None)
  }

  test("a merge patch sends null to clear a member and leaves out what is absent") {
    conditional()
    org().products.update(ProductId, UpdateProduct(accountingNumber = Patch.Null, name = Patch("x")))
    assertEquals(mock.requests.head.json, Some(Json.obj("accountingNumber" -> Json.Null, "name" -> Json.fromString("x"))))
    mock.reset()
    conditional()
    org().products.update(ProductId)
    assertEquals(mock.requests.head.json, Some(Json.obj()))
    assertEquals(Patch.fromOption(None), Patch.Null)
    assertEquals(Patch("a").toOption, Some("a"))
  }

  test("nested request objects are sent camelCase, None members left out") {
    org().products.create(
      createBody.copy(
        unitPrice = Some(Money(amount = "12.50", currency = "EUR")),
        initialStock = Some(InitialStock(quantity = Some("3"), lot = Some(InitialStockLot(number = "L1", bestBeforeDate = Some("2027-01-31")))))
      )
    )
    val body = mock.requests.head.json.get
    assertEquals(body.hcursor.downField("initialStock").focus, Some(Json.obj("quantity" -> Json.fromString("3"), "lot" -> Json.obj("number" -> Json.fromString("L1"), "bestBeforeDate" -> Json.fromString("2027-01-31")))))
    assertEquals(body.hcursor.downField("unitPrice").focus, Some(Json.obj("amount" -> Json.fromString("12.50"), "currency" -> Json.fromString("EUR"))))
  }

  // -- headers, versions, deprecation, the API key

  test("Myle-API-Version, Myle-Client, Accept-Language, Authorization; per-call language and headers") {
    client(config().copy(apiVersion = "2027-03-01", acceptLanguage = Some("fr"))).me.get()
    val h = mock.requests.head
    assertEquals(h.header("myle-api-version"), Some("2027-03-01"))
    assertEquals(h.header("accept-language"), Some("fr"))
    assertEquals(h.header("authorization"), Some("Bearer test-key"))
    assertEquals(h.header("myle-client"), Some(s"sdk-scala/${Version.sdk}"))
    assertEquals(h.header("accept"), Some("application/json"))
    client().me.get(options = RequestOptions(acceptLanguage = Some("en"), headers = Map("traceparent" -> "00-abc-def-01")))
    assertEquals(mock.requests(1).header("accept-language"), Some("en"))
    assertEquals(mock.requests(1).header("traceparent"), Some("00-abc-def-01"))
    assertEquals(mock.requests(1).header("myle-api-version"), Some(apiVersion))
    assertEquals(client().apiVersion, Version.api)
    client(config().copy(myleClient = Some("myapp/1.2.3"))).me.get()
    assertEquals(mock.requests(2).header("myle-client"), Some("myapp/1.2.3"))
  }

  test("a malformed apiVersion is refused before any call") {
    intercept[MyleError](client(config().copy(apiVersion = "latest")))
    assertEquals(mock.requests.size, 0)
  }

  test("Deprecation and Sunset call onDeprecation once per operation and client") {
    val notices = ListBuffer.empty[DeprecationNotice]
    val headers = Map(
      "Deprecation" -> "@1772323200",
      "Sunset" -> "Tue, 01 Sep 2027 00:00:00 GMT",
      "Link" -> "<https://developers.myleapp.fr/changelog/2027-03-01>; rel=\"deprecation\""
    )
    mock.on((r, _) => Some(Answer(200, headers, Some(if (r.path == "/me") successBody("getMe") else product(1)))))
    val c = client(config().copy(onDeprecation = Some(n => notices.synchronized(notices += n))))
    c.me.get()
    c.me.get()
    c.organization(Org).products.get(ProductId)
    assertEquals(notices.size, 2)
    assertEquals(
      notices.head,
      DeprecationNotice("getMe", "GET", "/me", apiVersion, Some("@1772323200"), Some("Tue, 01 Sep 2027 00:00:00 GMT"), Some("https://developers.myleapp.fr/changelog/2027-03-01"))
    )
    client(config().copy(onDeprecation = Some(n => notices.synchronized(notices += n)))).me.get()
    assertEquals(notices.size, 3, "another client notices again")
    assert(MyleConfig().onDeprecation.isDefined, "a warning by default")
    DeprecationNotice.warn(notices.head) // logs, never throws
  }

  test("the API key comes from MYLE_API_KEY; without one, only public operations are sent") {
    val saved = Env.lookup
    try {
      Env.lookup = Map("MYLE_API_KEY" -> "from-env").get
      MyleClient(MyleConfig(baseUrl = Some(mock.url), onDeprecation = None)).me.get()
      assertEquals(mock.requests.head.header("authorization"), Some("Bearer from-env"))
      Env.lookup = _ => None
      val anonymous = MyleClient(MyleConfig(baseUrl = Some(mock.url), onDeprecation = None))
      val e = intercept[MyleError](anonymous.me.get())
      assert(e.getMessage.contains("No API key"))
      assertEquals(mock.requests.size, 1)
      intercept[MyleError](await(MyleClient.future(MyleConfig(baseUrl = Some(mock.url))).me.get()))
      assert(anonymous.rights.list().firstPage().data.nonEmpty)
      assertEquals(mock.requests.last.header("authorization"), None)
      Env.lookup = Map("MYLE_BASE_URL" -> mock.url).get
      MyleClient("k").me.get()
      assertEquals(mock.requests.last.header("authorization"), Some("Bearer k"))
    } finally Env.lookup = saved
  }

  // -- tolerance

  test("401 is an AuthenticationError; an unknown code falls back on its status class") {
    mock.on((_, _) => Some(Answer(401, body = Some(envelope("auth.credential.something-new")))))
    val e = intercept[AuthenticationError](client().me.get())
    assertEquals(e.getClass.getName, classOf[AuthenticationError].getName)
    assertEquals(e.code, "auth.credential.something-new")
    mock.on((_, _) => Some(Answer(404, body = Some(envelope("core.not-found", Json.obj("kind" -> Json.fromString("product"), "name" -> Json.fromString(ProductId)))))))
    val found = intercept[CoreNotFoundError](org().products.get(ProductId))
    assertEquals(found.context.kind, "product")
    mock.on((_, _) => Some(Answer(418, body = Some(Json.fromString("teapot")))))
    val other = intercept[MyleApiError](client().me.get())
    assertEquals(other.getClass.getName, classOf[MyleApiError].getName)
    assertEquals(other.status, 418)
    mock.on((_, _) => Some(Answer(404, body = Some(envelope("core.not-found", Json.obj("kind" -> Json.fromInt(3)))))))
    assertEquals(intercept[MyleApiError](org().products.get(ProductId)).getClass.getName, classOf[NotFoundError].getName, "an unreadable context")
  }

  test("unknown members and enum values are kept") {
    val body = product(1).mapObject(_.add("status", Json.fromString("ARCHIVED")).add("newMember", Json.fromInt(1)))
    mock.on((_, _) => Some(Answer(200, body = Some(body))))
    val p = org().products.get(ProductId)
    assertEquals(p.status, ProductStatus("ARCHIVED"))
    assert(!p.status.isKnown)
    assert(ProductStatus.Active.isKnown)
    assertEquals(p.raw.hcursor.get[Int]("newMember").toOption, Some(1))
    val matched = p.status match {
      case ProductStatus.Active => "active"
      case other                => other.value
    }
    assertEquals(matched, "ARCHIVED")
  }

  test("an answer that is not what the operation returns is a MyleError") {
    mock.on((_, _) => Some(Answer(200, body = Some(Json.obj("unexpected" -> Json.True)))))
    val e = intercept[MyleError](client().me.get())
    assert(!e.isInstanceOf[MyleApiError])
  }

  // -- connections

  test("a timeout throws MyleTimeoutError after the retries") {
    mock.on((_, _) => Some(Slow(1500)))
    intercept[MyleTimeoutError](client(config(maxRetries = 1).copy(timeout = 200.millis)).me.get())
    assertEquals(mock.requests.size, 2)
    mock.on((_, _) => Some(Slow(1500)))
    intercept[MyleTimeoutError](client(config(maxRetries = 0)).me.get(options = RequestOptions(timeout = Some(100.millis))))
  }

  test("Duration.Inf means no timeout") {
    assertEquals(client(config().copy(timeout = Duration.Inf)).me.get().raw, successBody("getMe"))
  }

  test("a refused connection is a MyleConnectionError, not a timeout") {
    val down = MyleClient(MyleConfig(apiKey = Some("k"), baseUrl = Some("http://127.0.0.1:9"), maxRetries = 0))
    val e = intercept[MyleConnectionError](down.me.get())
    assert(!e.isInstanceOf[MyleTimeoutError])
    val f = intercept[MyleConnectionError](await(MyleClient.future(MyleConfig(apiKey = Some("k"), baseUrl = Some("http://127.0.0.1:9"), maxRetries = 0)).me.get()))
    assert(!f.isInstanceOf[MyleTimeoutError])
  }

  test("a cut answer is a MyleConnectionError, retried when safe") {
    mock.on((_, a) => if (a == 1) Some(Drop) else None)
    assertEquals(client(config(maxRetries = 1)).me.get().raw, successBody("getMe"))
    assertEquals(mock.requests.size, 2)
    mock.on((_, _) => Some(Drop))
    intercept[MyleConnectionError](client(config(maxRetries = 0)).me.get())
  }

  test("the Future client retries and fails with the typed error") {
    mock.on((_, a) => if (a == 1) Some(Answer(503, body = Some(envelope("core.unavailable")))) else None)
    val f = MyleClient.future(config())
    assertEquals(await(f.me.get()).raw, successBody("getMe"))
    assertEquals(mock.requests.size, 2)
    mock.on((_, _) => Some(Answer(404, body = Some(envelope("core.not-found", Json.obj("kind" -> Json.fromString("product"), "name" -> Json.fromString(ProductId)))))))
    val e = intercept[CoreNotFoundError](await(f.organization(Org).products.get(ProductId)))
    assertEquals(e.context.name, ProductId)
    f.close()
  }

  // -- files

  private val InvoiceId = "invoice_0193a7c2-5b1e-7c3d-9f40-1a2b3c4d5e6f"
  private val InvoicePath = s"/organizations/$Org/invoices/$InvoiceId"
  private def pdfFixture = files.find(f => str(f, "id") == "getInvoicePdf").get

  private def pdfWith(disposition: Option[String]): Unit = mock.on { (r, _) =>
    if (r.path != InvoicePath) None
    else Some(Bytes(200, Map("Content-Type" -> "application/pdf") ++ disposition.map("Content-Disposition" -> _), fileBytes(pdfFixture)))
  }

  test("downloadPdf with format facturx sends Accept: application/pdf and ?format=facturx; the bytes are untouched") {
    val bytes = fileBytes(pdfFixture)
    assert(bytes.containsSlice(Array(0xe2, 0xe3, 0xcf, 0xd3).map(_.toByte)), "the fixture holds non-UTF-8 bytes")
    val pdf = org().invoices.downloadPdf(InvoiceId, GetInvoicePdfParams(format = Some(InvoiceFormat.Facturx)))
    val r = mock.requests.head
    assertEquals(r.method, "GET")
    assertEquals(r.path, InvoicePath)
    assertEquals(r.header("accept"), Some("application/pdf"))
    assertEquals(r.query, List("format" -> "facturx"))
    assert(java.util.Arrays.equals(pdf.data, bytes))
    assertEquals(pdf.contentType, "application/pdf")
    assertEquals(pdf.filename, Some(str(pdfFixture, "filename")))
    assertEquals(pdf.lastResponse.status, 200)
    assertEquals(pdf.requestId, Some(requestId))
  }

  test("the JSON get sends Accept: application/json and no format") {
    val invoice = org().invoices.get(InvoiceId)
    val r = mock.requests.head
    assertEquals(r.header("accept"), Some("application/json"))
    assertEquals(r.param("format"), None)
    assertEquals(invoice.raw, successBody("getInvoice"))
  }

  test("the file name of Content-Disposition: RFC 5987 first, last path segment only, nothing usable is None") {
    val table = List(
      Some("inline; filename=\"F.pdf\"; filename*=UTF-8''Facture%20%C3%A9t%C3%A9.pdf") -> Some("Facture été.pdf"),
      Some("attachment; filename=\"../../etc/passwd\"") -> Some("passwd"),
      Some("attachment; filename=plain.pdf") -> Some("plain.pdf"),
      Some("attachment; filename=\"..\"") -> None,
      Some("inline") -> None,
      None -> None
    )
    for ((header, expected) <- table) {
      assertEquals(FileDownload.filenameOf(header), expected, header)
      pdfWith(header)
      assertEquals(org().invoices.downloadPdf(InvoiceId).filename, expected, header)
    }
  }

  test("a file method retries a 429, then answers the file") {
    mock.on { (_, a) =>
      if (a == 1) Some(Answer(429, Map("Retry-After" -> "0"), Some(envelope("core.rate-limited", Json.obj("policy" -> Json.fromString("read"))))))
      else None
    }
    val pdf = org().invoices.downloadPdf(InvoiceId)
    assertEquals(mock.requests.size, 2)
    assert(java.util.Arrays.equals(pdf.data, fileBytes(pdfFixture)))
    assertEquals(mock.requests.map(_.header("accept")), List(Some("application/pdf"), Some("application/pdf")))
  }

  test("an error answer of a file method is thrown as its class (Future client too)") {
    mock.on((_, _) => Some(Answer(404, body = Some(envelope("core.not-found", Json.obj("kind" -> Json.fromString("invoice"), "name" -> Json.fromString(InvoiceId)))))))
    val e = intercept[CoreNotFoundError](org().invoices.downloadPdf(InvoiceId))
    assertEquals(e.context.name, InvoiceId)
    val f = MyleClient.future(config())
    intercept[CoreNotFoundError](await(f.organization(Org).invoices.downloadPdf(InvoiceId)))
    f.close()
  }

  test("save writes the exact bytes and answers the path") {
    val pdf = org().invoices.downloadPdf(InvoiceId)
    val dir = java.nio.file.Files.createTempDirectory(java.nio.file.Paths.get("target"), "save-")
    try {
      val target = dir.resolve(pdf.filename.get)
      assertEquals(pdf.save(target), target)
      assert(java.util.Arrays.equals(java.nio.file.Files.readAllBytes(target), fileBytes(pdfFixture)))
      java.nio.file.Files.delete(target)
    } finally java.nio.file.Files.delete(dir)
  }
}
