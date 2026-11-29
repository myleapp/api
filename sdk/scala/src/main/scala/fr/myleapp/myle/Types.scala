// Copied by sdk/generator from sdk/generator/templates/scala/src/main/scala/fr/myleapp/myle/Types.scala: edit the template.
package fr.myleapp.myle

import java.net.URLDecoder
import java.nio.charset.{Charset, StandardCharsets}

import scala.concurrent.duration.Duration
import scala.util.Try

import io.circe.{Encoder, Json}

/** The headers of a response, in the order received; names are matched case-insensitively. */
final case class Headers(all: Seq[(String, String)]) {

  /** The first value of `name`, if the response carries it. */
  def get(name: String): Option[String] = all.collectFirst { case (k, v) if k.equalsIgnoreCase(name) => v }

  /** Every value of `name`. */
  def getAll(name: String): Seq[String] = all.collect { case (k, v) if k.equalsIgnoreCase(name) => v }
}

object Headers {
  val empty: Headers = Headers(Nil)
}

/** What the HTTP response of a call said, besides its body.
  *
  * @param status
  *   the HTTP status: 200, 201…
  * @param headers
  *   every header of the response
  * @param requestId
  *   `Myle-Request-Id`: the request's id in Myle's logs, for support
  * @param idempotentReplayed
  *   `Myle-Idempotent-Replayed: true`: the answer replays an earlier call made with the same idempotency key
  */
final case class ResponseInfo(status: Int, headers: Headers, requestId: Option[String], idempotentReplayed: Boolean)

/** A resource or a detail as the API returned it: typed members, plus `raw` (the JSON as received, unknown members
  * included), `etag` (its version, for `IfMatch`) and `lastResponse`.
  *
  * The three are not part of the case class: `copy()` gives an object without them, and `==` ignores them.
  */
trait MyleObject {
  @transient private[myle] var myleMeta: MyleObject.Meta = MyleObject.Meta.empty

  /** The JSON object as received (camelCase members, unknown ones included). */
  def raw: Json = myleMeta.raw

  /** The `ETag` of this version of the resource, for `IfMatch`; `None` when the API sent none. */
  def etag: Option[String] = myleMeta.etag

  /** The HTTP response this resource came in (`None` for a nested object). */
  def lastResponse: Option[ResponseInfo] = myleMeta.response
}

object MyleObject {
  private[myle] final case class Meta(raw: Json, etag: Option[String], response: Option[ResponseInfo])

  private[myle] object Meta {
    val empty: Meta = Meta(Json.obj(), None, None)
  }

  /** Keeps the JSON `obj` was decoded from. */
  private[myle] def keep[A <: MyleObject](obj: A, raw: Json): A = {
    obj.myleMeta = Meta(raw, None, None)
    obj
  }

  /** Attaches the response a returned resource came in (its `ETag` included). */
  private[myle] def attach[A](value: A, info: ResponseInfo): A = {
    value match {
      case o: MyleObject => o.myleMeta = o.myleMeta.copy(etag = info.headers.get("ETag"), response = Some(info))
      case _             => ()
    }
    value
  }
}

/** A member of a merge patch (`application/merge-patch+json`, RFC 7396): left out, sent as `null` (which clears it)
  * or sent with a value.
  *
  * {{{
  * UpdateArticle(name = Patch("Foin de luzerne"), accountingNumber = Patch.Null) // tags: Patch.Absent, untouched
  * }}}
  */
sealed trait Patch[+A] extends scala.Product with Serializable {

  /** The value, when there is one. */
  def toOption: Option[A] = this match {
    case Patch.Value(v) => Some(v)
    case _              => None
  }

  /** Whether the member is sent (as a value or as `null`). */
  def isSent: Boolean = this != Patch.Absent
}

object Patch {

  /** Left out of the patch: the member keeps its value. The default. */
  case object Absent extends Patch[Nothing]

  /** Sent as `null`: the member is cleared. */
  case object Null extends Patch[Nothing]

  /** Sent with this value. */
  final case class Value[+A](value: A) extends Patch[A]

  /** `Patch.Value(value)`. */
  def apply[A](value: A): Patch[A] = Value(value)

  /** `Some(v)` → `Value(v)`, `None` → `Null` (cleared). */
  def fromOption[A](value: Option[A]): Patch[A] = value.fold[Patch[A]](Null)(Value(_))
}

/** The version of a resource a write is conditioned on (`If-Match`): its `etag`, or the resource itself as a call
  * returned it. If someone changed it since, the call fails with `CorePreconditionFailedError` (412).
  */
sealed trait IfMatch extends scala.Product with Serializable {
  private[myle] def header: Option[String] = this match {
    case IfMatch.Etag(e)        => Some(e)
    case IfMatch.Unconditional  => None
  }
}

object IfMatch {

  /** No condition: the write applies whatever the current version. The default. */
  case object Unconditional extends IfMatch

  /** An `ETag`, as a response gave it (quotes included: `"2"`). */
  final case class Etag(value: String) extends IfMatch

  /** The etag of `resource`, as a call returned it (unconditional when it came without one). */
  def apply(resource: MyleObject): IfMatch = resource.etag.fold[IfMatch](Unconditional)(Etag(_))

  /** An etag, as a response gave it (quotes included: `"2"`). */
  def apply(etag: String): IfMatch = Etag(etag)
}

/** The options of one call; each overrides the client's setting for this call only.
  *
  * @param timeout
  *   how long to wait for the answer of an attempt (`Duration.Inf` for no limit)
  * @param maxRetries
  *   how many times to retry
  * @param headers
  *   more headers (`traceparent`…)
  * @param acceptLanguage
  *   the language of the error message: `fr` or `en`
  */
final case class RequestOptions(
    timeout: Option[Duration] = None,
    maxRetries: Option[Int] = None,
    headers: Map[String, String] = Map.empty,
    acceptLanguage: Option[String] = None
)

object RequestOptions {
  val default: RequestOptions = RequestOptions()
}

/** What `onDeprecation` receives when an operation is answered with an older behavior.
  *
  * @param operationId
  *   the operation (`getMe`)
  * @param method
  *   its HTTP method
  * @param path
  *   its path template: `/organizations/{id}/articles`
  * @param apiVersion
  *   the `Myle-API-Version` the client sent
  * @param deprecation
  *   the `Deprecation` header (RFC 9745, `@<unix seconds>`)
  * @param sunset
  *   the `Sunset` header (RFC 8594): when the behavior stops being served, if set
  * @param link
  *   the changelog page of the change (`Link: <…>; rel="deprecation"`)
  */
final case class DeprecationNotice(
    operationId: String,
    method: String,
    path: String,
    apiVersion: String,
    deprecation: Option[String],
    sunset: Option[String],
    link: Option[String]
) {

  /** The notice as a sentence. */
  def message: String = {
    val until = sunset.fold("")(s => s" and served until $s")
    val see = link.fold(".")(l => s": $l")
    s"Myle API: $method $path ($operationId) answered with the behavior of Myle-API-Version $apiVersion, which is " +
      s"deprecated$until. Move to a newer apiVersion$see"
  }
}

object DeprecationNotice {

  /** The default `onDeprecation`: a warning through the JDK's `System.Logger` (`fr.myleapp.myle`). */
  val warn: DeprecationNotice => Unit = notice =>
    System.getLogger("fr.myleapp.myle").log(System.Logger.Level.WARNING, notice.message)
}

/** A file a call answered (`invoices.downloadPdf`): its bytes as received (never decoded), its name and its media
  * type.
  *
  * {{{
  * val pdf = client.organization("organization_…").invoices.downloadPdf("invoice_…")
  * pdf.save(java.nio.file.Paths.get(pdf.filename.getOrElse("invoice.pdf")))
  * }}}
  *
  * A plain class, not a case class: `==` compares the object, never the bytes (`data.sameElements(other.data)` does).
  *
  * @param data
  *   the file's bytes, as received
  * @param filename
  *   its name, from `Content-Disposition` (`FA-2026-0042.pdf`, the last path segment only); `None` when the API sent
  *   none
  * @param contentType
  *   its media type, from `Content-Type` (`application/pdf`)
  * @param lastResponse
  *   the HTTP response it came in
  */
final class FileDownload(
    val data: Array[Byte],
    val filename: Option[String],
    val contentType: String,
    val lastResponse: ResponseInfo
) {

  /** Writes the bytes to `path` (replacing the file) and answers the path. */
  def save(path: java.nio.file.Path): java.nio.file.Path = java.nio.file.Files.write(path, data)

  /** `Myle-Request-Id` of the response. */
  def requestId: Option[String] = lastResponse.requestId

  override def toString: String = s"FileDownload(${filename.getOrElse("?")}, $contentType, ${data.length} bytes)"
}

object FileDownload {
  private val Extended = """(?i)filename\*\s*=\s*([^']*)'[^']*'([^;]+)""".r.unanchored
  private val Plain = "(?i)filename\\s*=\\s*(?:\"((?:[^\"\\\\]|\\\\.)*)\"|([^;]+))".r.unanchored

  /** The file name of a `Content-Disposition` header (RFC 6266): `filename*=UTF-8''…` when sent, else `filename`;
    * only the last path segment is kept, so it never names another directory. `None` without a usable name.
    */
  def filenameOf(disposition: Option[String]): Option[String] = disposition.flatMap { d =>
    val extended = d match {
      case Extended(charset, value) =>
        Try {
          val cs = if (charset.trim.isEmpty) StandardCharsets.UTF_8 else Charset.forName(charset.trim)
          URLDecoder.decode(value.trim.replace("+", "%2B"), cs)
        }.toOption
      case _ => None
    }
    val name = extended.orElse(d match {
      case Plain(quoted, bare) => Option(quoted).map(_.replaceAll("""\\(.)""", "$1")).orElse(Option(bare).map(_.trim))
      case _                   => None
    })
    name.map(_.split("[\\\\/]", -1).last.trim).filterNot(n => n.isEmpty || n == "." || n == "..")
  }

  private[myle] def of(data: Array[Byte], info: ResponseInfo, accept: Option[String]): FileDownload =
    new FileDownload(
      data,
      filenameOf(info.headers.get("Content-Disposition")),
      info.headers.get("Content-Type").orElse(accept).getOrElse("application/octet-stream"),
      info
    )
}

/** What the generated codecs share. */
private[myle] object Codecs {

  /** A member of a request object: a value, `null` (`Patch.Null`) or nothing (`Patch.Absent`). */
  def patch[A](name: String, value: Patch[A])(implicit encoder: Encoder[A]): Option[(String, Json)] = value match {
    case Patch.Absent   => None
    case Patch.Null     => Some(name -> Json.Null)
    case Patch.Value(v) => Some(name -> encoder(v))
  }

  /** An optional member of a request object: left out when `None`. */
  def optional[A](name: String, value: Option[A])(implicit encoder: Encoder[A]): Option[(String, Json)] =
    value.map(v => name -> encoder(v))

  /** A member always sent. */
  def required[A](name: String, value: A)(implicit encoder: Encoder[A]): Option[(String, Json)] =
    Some(name -> encoder(value))
}

/** Where the client reads what the caller did not give: `MYLE_API_KEY`, `MYLE_BASE_URL`. Replaceable in tests. */
private[myle] object Env {
  @volatile var lookup: String => Option[String] = name => sys.env.get(name)

  def get(name: String): Option[String] = lookup(name).filter(_.nonEmpty)
}
