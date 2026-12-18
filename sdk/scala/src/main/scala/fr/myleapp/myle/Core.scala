// Copied by sdk/generator from sdk/generator/templates/scala/src/main/scala/fr/myleapp/myle/Core.scala: edit the template.
package fr.myleapp.myle

import java.net.URLEncoder
import java.nio.charset.StandardCharsets
import java.time.{Instant, ZonedDateTime}
import java.time.format.DateTimeFormatter
import java.util.UUID
import java.util.concurrent.{ConcurrentHashMap, Executors, ScheduledExecutorService, ThreadFactory, TimeUnit}

import scala.annotation.tailrec
import scala.concurrent.{ExecutionContext, Future, Promise}
import scala.concurrent.duration._
import scala.util.{Failure, Success, Try}

import io.circe.{Decoder, Json}
import sttp.client4.{asByteArrayAlways, basicRequest, multipart, Backend, DuplicateHeaderBehavior, Response, SttpClientException, SyncBackend}
import sttp.model.{Header, Method, Uri}

/** The settings of a client. Every member has a default: `MyleConfig()` reads the key from `MYLE_API_KEY`.
  *
  * @param apiKey
  *   an API key, user or organization (opaque); `MYLE_API_KEY` when not given
  * @param apiVersion
  *   the `Myle-API-Version` to send (`YYYY-MM-DD`); the contract date this SDK was generated against by default
  * @param baseUrl
  *   `MYLE_BASE_URL`, else `https://api.myleapp.fr`
  * @param maxRetries
  *   retries of a failed call (network, 429, 5xx when safe to repeat); 2
  * @param timeout
  *   how long an attempt may wait for its answer; 60 s (`Duration.Inf` for no limit)
  * @param acceptLanguage
  *   the language of error messages: `fr` or `en` (the API's default)
  * @param defaultHeaders
  *   headers sent with every request
  * @param onDeprecation
  *   called once per operation answered with an older behavior (`Deprecation`, `Sunset`); a warning through
  *   `System.Logger` by default, `None` to stay silent
  * @param myleClient
  *   the `Myle-Client` header (`<platform>/<version>`); `sdk-scala/<version>` by default
  */
final case class MyleConfig(
    apiKey: Option[String] = None,
    apiVersion: String = Version.api,
    baseUrl: Option[String] = None,
    maxRetries: Int = Core.DefaultMaxRetries,
    timeout: Duration = Core.DefaultTimeout,
    acceptLanguage: Option[String] = None,
    defaultHeaders: Map[String, String] = Map.empty,
    onDeprecation: Option[DeprecationNotice => Unit] = Some(DeprecationNotice.warn),
    myleClient: Option[String] = None
)

/** What a resource method asks the client to send. */
private[myle] final case class Request(
    operationId: String,
    method: String,
    pathTemplate: String,
    path: String,
    query: List[(String, String)] = Nil,
    body: Option[Json] = None,
    multipart: Option[MultipartBody] = None,
    contentType: Option[String] = None,
    accept: Option[String] = None,
    idempotent: Boolean = false,
    idempotencyKey: Option[String] = None,
    ifMatch: IfMatch = IfMatch.Unconditional,
    retrySafe: Boolean = false,
    authenticated: Boolean = true,
    options: RequestOptions = RequestOptions.default
) {

  /** The request of the page at `cursor`: it replaces the cursor the caller gave (which starts the listing there). */
  def withCursor(cursor: String): Request = copy(query = query.filterNot(_._1 == "cursor") :+ ("cursor" -> cursor))
}

private[myle] object Request {

  /** `/organizations/{id}/articles` with each id percent-encoded. */
  def path(template: String, ids: (String, String)*): String =
    ids.foldLeft(template) { case (p, (name, value)) => p.replace(s"{$name}", Core.encodeSegment(value)) }

  /** The query parameters actually given: `None` left out, lists as repeated parameters. */
  def query(pairs: (String, Any)*): List[(String, String)] = pairs.toList.flatMap {
    case (_, None)            => Nil
    case (k, Some(v))         => List(k -> Core.queryValue(v))
    case (k, vs: Iterable[_]) => vs.toList.map(v => k -> Core.queryValue(v))
    case (k, v)               => List(k -> Core.queryValue(v))
  }
}

/** A successful answer: its bytes and what the response said about them. */
private[myle] final case class Raw(body: Array[Byte], info: ResponseInfo)

/** The HTTP layer every resource calls: authentication, `Myle-API-Version`, `Myle-Client`, `Idempotency-Key`,
  * `If-Match`, retries with backoff (honoring `Retry-After`), timeouts, error answers turned into typed errors and
  * the one-time `Deprecation` / `Sunset` notice. `SyncCore` and `FutureCore` run the same steps.
  */
private[myle] abstract class Core(config: MyleConfig) {
  import Core._

  val apiKey: Option[String] = config.apiKey.filter(_.nonEmpty).orElse(Env.get("MYLE_API_KEY"))
  val apiVersion: String = config.apiVersion
  if (!apiVersion.matches("""\d{4}-\d{2}-\d{2}"""))
    throw new MyleError(s"apiVersion must be a date, YYYY-MM-DD: $apiVersion")
  val baseUrl: String = config.baseUrl.orElse(Env.get("MYLE_BASE_URL")).getOrElse(DefaultBaseUrl).stripSuffix("/")
  val myleClient: String = config.myleClient.getOrElse(s"sdk-scala/${Version.sdk}")
  private val warned = ConcurrentHashMap.newKeySet[String]()


  /** The HTTP request of `r`; throws when it cannot be sent (no API key). */
  protected def prepare(r: Request): Prepared = {
    if (r.authenticated && apiKey.isEmpty)
      throw new MyleError("No API key: pass apiKey to the client or set the MYLE_API_KEY environment variable.")
    val options = r.options
    val headers = Vector.newBuilder[(String, String)]
    headers += "Accept" -> r.accept.getOrElse("application/json")
    headers += "Myle-API-Version" -> apiVersion
    headers += "Myle-Client" -> myleClient
    headers ++= config.defaultHeaders
    apiKey.foreach(k => headers += "Authorization" -> s"Bearer $k")
    options.acceptLanguage.orElse(config.acceptLanguage).foreach(l => headers += "Accept-Language" -> l)
    if (r.body.isDefined) headers += "Content-Type" -> r.contentType.getOrElse("application/json")
    // One key per call, chosen before the first attempt: every retry sends the same one.
    if (r.idempotent) headers += "Idempotency-Key" -> r.idempotencyKey.getOrElse(UUID.randomUUID().toString)
    r.ifMatch.header.foreach(e => headers += "If-Match" -> e)
    headers ++= options.headers
    val timeout = options.timeout.getOrElse(config.timeout)
    val uri = Uri.unsafeParse(baseUrl + r.path).addParams(r.query: _*)
    val base = basicRequest.method(Method.unsafeApply(r.method), uri).response(asByteArrayAlways)
    val withBody = r.multipart match {
      case Some(m) =>
        // A file upload: sttp writes the boundary and the Content-Type of the multipart body itself.
        val file = multipart(m.fileField, m.file.bytes)
          .fileName(m.fileName)
          .contentType(m.file.contentType.getOrElse("application/octet-stream"))
        base.multipartBody(m.fields.map { case (k, v) => multipart(k, v) } :+ file)
      case None => r.body.fold(base)(b => base.body(b.noSpaces.getBytes(StandardCharsets.UTF_8)))
    }
    val request = headers.result().foldLeft(withBody) { case (req, (k, v)) => req.header(Header(k, v), DuplicateHeaderBehavior.Replace) }
    Prepared(request.readTimeout(timeout), options.maxRetries.getOrElse(config.maxRetries), timeout)
  }

  /** What to do after attempt `attempt` (0 for the first) of `r` ended with `result`. */
  protected def step(r: Request, p: Prepared, attempt: Int, result: Try[Response[Array[Byte]]]): Step = {
    val retriesLeft = attempt < p.maxRetries
    result match {
      case Failure(e) =>
        transportError(r, p.timeout, e) match {
          case Some(_) if r.retrySafe && retriesLeft => Again(backoff(attempt))
          case Some(error)                           => Fail(error)
          case None                                  => Fail(e)
        }
      case Success(response) =>
        val info = infoOf(response)
        notice(r, info)
        if (response.code.isSuccess) Done(Raw(response.body, info))
        else {
          val error = errorOf(response.body, info)
          val wait = error.retryAfter
          if (retryable(r, error) && retriesLeft && wait.forall(_ <= MaxRetryAfter)) Again(wait.getOrElse(backoff(attempt)))
          else Fail(error)
        }
    }
  }

  private def transportError(r: Request, timeout: Duration, e: Throwable): Option[MyleConnectionError] = e match {
    case t: SttpClientException.TimeoutException =>
      Some(new MyleTimeoutError(s"No answer to ${r.method} ${r.pathTemplate} within $timeout", t))
    case t: java.net.http.HttpTimeoutException =>
      Some(new MyleTimeoutError(s"No answer to ${r.method} ${r.pathTemplate} within $timeout", t))
    case t: SttpClientException =>
      Some(new MyleConnectionError(s"The request to ${r.method} ${r.pathTemplate} failed: ${causeOf(t)}", t))
    case t: java.io.IOException =>
      Some(new MyleConnectionError(s"The request to ${r.method} ${r.pathTemplate} failed: ${causeOf(t)}", t))
    case _ => None
  }

  private def causeOf(e: Throwable): String = Option(e.getCause).getOrElse(e).toString

  private def infoOf(response: Response[Array[Byte]]): ResponseInfo = {
    val headers = Headers(response.headers.map(h => h.name -> h.value))
    ResponseInfo(
      response.code.code,
      headers,
      headers.get("Myle-Request-Id"),
      headers.get("Myle-Idempotent-Replayed").contains("true")
    )
  }

  private def errorOf(body: Array[Byte], info: ResponseInfo): MyleApiError = {
    val text = new String(body, StandardCharsets.UTF_8)
    val envelope = io.circe.parser.parse(text).toOption.flatMap(_.asObject)
    def member(name: String): Option[String] = envelope.flatMap(_(name)).flatMap(_.asString)
    val context = envelope.flatMap(_("context")).filter(_.isObject).getOrElse(Json.obj())
    val message = member("error").getOrElse(text.take(500))
    MyleApiError.from(
      ErrorDetails(
        status = info.status,
        code = member("code").getOrElse(""),
        rawContext = context,
        message = if (message.isEmpty) s"HTTP ${info.status}" else message,
        requestId = member("request_id").orElse(info.requestId),
        headers = info.headers,
        body = text,
        retryAfter = parseRetryAfter(info.headers.get("Retry-After"))
      )
    )
  }

  private def retryable(r: Request, error: MyleApiError): Boolean =
    error.status == 429 || // refused before anything ran
      error.code == "core.idempotency-key-in-use" || // the first call with this key still runs
      (r.retrySafe && (error.status >= 500 || error.status == 408))

  private def notice(r: Request, info: ResponseInfo): Unit = {
    val deprecation = info.headers.get("Deprecation")
    val sunset = info.headers.get("Sunset")
    config.onDeprecation match {
      case Some(callback) if (deprecation.isDefined || sunset.isDefined) && warned.add(r.operationId) =>
        val link = info.headers.get("Link").flatMap(l => LinkDeprecation.findFirstMatchIn(l).map(_.group(1)))
        callback(DeprecationNotice(r.operationId, r.method, r.pathTemplate, apiVersion, deprecation, sunset, link))
      case _ => ()
    }
  }

  /** The JSON of a successful answer (`Json.Null` when empty). */
  protected def json(r: Request, raw: Raw): Json =
    if (raw.body.isEmpty) Json.Null
    else
      io.circe.parser.parse(new String(raw.body, StandardCharsets.UTF_8)) match {
        case Right(j) => j
        case Left(e)  => throw new MyleError(s"The answer to ${r.method} ${r.pathTemplate} is not JSON: ${e.message}")
      }

  protected def decode[A](r: Request, raw: Raw)(implicit decoder: Decoder[A]): A =
    decoder.decodeJson(json(r, raw)) match {
      case Right(a) => MyleObject.attach(a, raw.info)
      case Left(e)  => throw new MyleError(s"The answer to ${r.method} ${r.pathTemplate} cannot be read: $e")
    }

  /** One page of a list: its items and, when the operation pages with a cursor, the next one. */
  protected def pageOf[A](r: Request, raw: Raw, followsCursor: Boolean)(implicit
      decoder: Decoder[A]
  ): (List[A], Option[String]) = {
    val c = json(r, raw).hcursor
    val read = for {
      data <- c.getOrElse[List[A]]("data")(Nil)
      next <- if (followsCursor) c.getOrElse[Option[String]]("nextCursor")(None) else Right(None)
    } yield (data, next)
    read match {
      case Right(page) => page
      case Left(e)     => throw new MyleError(s"The answer to ${r.method} ${r.pathTemplate} cannot be read: $e")
    }
  }

  /** Releases the backend, unless it was the caller's. */
  def close(): Unit
}

private[myle] object Core {
  final case class Prepared(request: sttp.client4.Request[Array[Byte]], maxRetries: Int, timeout: Duration)

  /** What follows an attempt: the answer, another attempt after a delay, or the error. */
  sealed trait Step
  final case class Done(raw: Raw) extends Step
  final case class Again(delay: FiniteDuration) extends Step
  final case class Fail(error: Throwable) extends Step

  val DefaultBaseUrl = "https://api.myleapp.fr"
  val DefaultTimeout: FiniteDuration = 60.seconds
  val DefaultMaxRetries = 2

  /** A `Retry-After` longer than this is not waited for: the error is raised, with its `retryAfter`. */
  val MaxRetryAfter: FiniteDuration = 60.seconds

  private val LinkDeprecation = """(?i)<([^>]+)>\s*;\s*rel="?deprecation"?""".r

  def encodeSegment(value: String): String = URLEncoder.encode(value, StandardCharsets.UTF_8).replace("+", "%20")

  def queryValue(value: Any): String = value match {
    case b: Boolean => if (b) "true" else "false"
    case other      => other.toString
  }

  /** `Retry-After`: a number of seconds or an HTTP date. */
  def parseRetryAfter(value: Option[String]): Option[FiniteDuration] = value.map(_.trim).flatMap { v =>
    Try(BigDecimal(v)).toOption
      .map(s => math.max(0L, (s * 1000).toLong).millis)
      .orElse(Try(ZonedDateTime.parse(v, DateTimeFormatter.RFC_1123_DATE_TIME)).toOption.map { when =>
        math.max(0L, when.toInstant.toEpochMilli - Instant.now().toEpochMilli).millis
      })
  }

  /** Exponential backoff with jitter: about 0.5 s, 1 s, 2 s… up to 8 s, each shortened by up to a quarter. */
  def backoff(attempt: Int): FiniteDuration = {
    val seconds = math.min(8.0, 0.5 * math.pow(2, attempt.toDouble)) * (1 - scala.util.Random.nextDouble() * 0.25)
    (seconds * 1000).toLong.millis
  }

  /** The timer of the `Future` client's waits (one daemon thread for every client). */
  lazy val timer: ScheduledExecutorService = Executors.newSingleThreadScheduledExecutor(new ThreadFactory {
    def newThread(r: Runnable): Thread = {
      val t = new Thread(r, "myle-retry-timer")
      t.setDaemon(true)
      t
    }
  })

  def sleep(delay: FiniteDuration): Future[Unit] = {
    val p = Promise[Unit]()
    timer.schedule(new Runnable { def run(): Unit = { p.success(()); () } }, delay.toMillis, TimeUnit.MILLISECONDS)
    p.future
  }
}

/** The synchronous HTTP core: each call blocks its thread until the answer (retries included). */
private[myle] final class SyncCore(config: MyleConfig, backend: Option[SyncBackend]) extends Core(config) {
  import Core._
  private val http: SyncBackend = backend.getOrElse(sttp.client4.DefaultSyncBackend())

  def send(r: Request): Raw = {
    val p = prepare(r)
    @tailrec def loop(attempt: Int): Raw = step(r, p, attempt, Try(p.request.send(http))) match {
      case Done(raw) => raw
      case Again(delay) =>
        Thread.sleep(delay.toMillis)
        loop(attempt + 1)
      case Fail(error) => throw error
    }
    loop(0)
  }

  def single[A: Decoder](r: Request): A = decode[A](r, send(r))

  def empty(r: Request): Unit = { send(r); () }

  def file(r: Request): FileDownload = {
    val raw = send(r)
    FileDownload.of(raw.body, raw.info, r.accept)
  }

  def list[A: Decoder](r: Request, followsCursor: Boolean): Paginator[A] = {
    def fetch(request: Request): Page[A] = {
      val raw = send(request)
      val (data, next) = pageOf[A](request, raw, followsCursor)
      new Page[A](data, next, raw.info, cursor => fetch(r.withCursor(cursor)))
    }
    new Paginator[A](() => fetch(r))
  }

  def close(): Unit = if (backend.isEmpty) http.close()
}

/** The asynchronous HTTP core: each call answers a `Future`; waits between retries hold no thread. */
private[myle] final class FutureCore(config: MyleConfig, backend: Option[Backend[Future]])(implicit
    ec: ExecutionContext
) extends Core(config) {
  import Core._
  private val http: Backend[Future] = backend.getOrElse(sttp.client4.DefaultFutureBackend())

  def send(r: Request): Future[Raw] = Try(prepare(r)) match {
    case Failure(e) => Future.failed(e)
    case Success(p) =>
      def loop(attempt: Int): Future[Raw] = {
        val sent = Try(p.request.send(http)) match {
          case Success(f) => f
          case Failure(e) => Future.failed(e)
        }
        sent.transform(result => Success(step(r, p, attempt, result))).flatMap {
          case Done(raw)    => Future.successful(raw)
          case Again(delay) => Core.sleep(delay).flatMap(_ => loop(attempt + 1))
          case Fail(error)  => Future.failed(error)
        }
      }
      loop(0)
  }

  def single[A: Decoder](r: Request): Future[A] = send(r).map(raw => decode[A](r, raw))

  def empty(r: Request): Future[Unit] = send(r).map(_ => ())

  def file(r: Request): Future[FileDownload] = send(r).map(raw => FileDownload.of(raw.body, raw.info, r.accept))

  def list[A: Decoder](r: Request, followsCursor: Boolean): FuturePaginator[A] = {
    def fetch(request: Request): Future[FuturePage[A]] = send(request).map { raw =>
      val (data, next) = pageOf[A](request, raw, followsCursor)
      new FuturePage[A](data, next, raw.info, cursor => fetch(r.withCursor(cursor)))
    }
    new FuturePaginator[A](() => fetch(r))
  }

  def close(): Unit = if (backend.isEmpty) { http.close(); () }
}
