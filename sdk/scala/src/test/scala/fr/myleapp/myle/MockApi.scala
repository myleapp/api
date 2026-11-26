package fr.myleapp.myle

import java.net.{InetSocketAddress, URLDecoder}
import java.nio.charset.StandardCharsets
import java.util.concurrent.{CopyOnWriteArrayList, Executors}

import scala.jdk.CollectionConverters._

import com.sun.net.httpserver.{HttpExchange, HttpServer}
import io.circe.{Json, JsonObject}

/** A request the mock received. */
final case class Received(method: String, path: String, query: List[(String, String)], headers: Map[String, String], body: Array[Byte]) {
  def header(name: String): Option[String] = headers.get(name.toLowerCase)
  def param(name: String): Option[String] = query.collectFirst { case (k, v) if k == name => v }
  def params(name: String): List[String] = query.collect { case (k, v) if k == name => v }
  def json: Option[Json] = if (body.isEmpty) None else io.circe.parser.parse(new String(body, StandardCharsets.UTF_8)).toOption
}

/** What the mock answers. */
sealed trait Reply
final case class Answer(status: Int, headers: Map[String, String] = Map.empty, body: Option[Json] = None) extends Reply
final case class Bytes(status: Int, headers: Map[String, String], body: Array[Byte]) extends Reply

/** Cuts the connection in the middle of the answer. */
case object Drop extends Reply

/** Waits, then answers the fixture. */
final case class Slow(millis: Long) extends Reply

object Fixtures {
  val all: Json = {
    val source = scala.io.Source.fromResource("examples.json")(scala.io.Codec.UTF8)
    try io.circe.parser.parse(source.mkString).fold(throw _, identity)
    finally source.close()
  }
  val operations: List[JsonObject] = all.hcursor.downField("operations").focus.flatMap(_.asArray).get.toList.flatMap(_.asObject)
  val files: List[JsonObject] = all.hcursor.downField("files").focus.flatMap(_.asArray).get.toList.flatMap(_.asObject)
  val apiVersion: String = all.hcursor.get[String]("apiVersion").toOption.get
  val requestId: String = all.hcursor.get[String]("requestId").toOption.get
  val errorClasses: Map[String, String] = all.hcursor.get[Map[String, String]]("errorClasses").toOption.get

  def str(o: JsonObject, path: String*): String = at(o, path: _*).flatMap(_.asString).get
  def at(o: JsonObject, path: String*): Option[Json] =
    path.foldLeft(Option(Json.fromJsonObject(o)))((j, k) => j.flatMap(_.asObject).flatMap(_(k)))

  def operation(id: String): JsonObject = operations.find(o => str(o, "id") == id).get

  /** The path of an operation with the fixture's ids, as sent (percent-encoded). */
  def concretePath(op: JsonObject): String = {
    val ids = at(op, "request", "pathParams").flatMap(_.asObject).get
    ids.toList.foldLeft(str(op, "path")) { case (p, (k, v)) => p.replace(s"{$k}", Core.encodeSegment(v.asString.get)) }
  }

  /** The bytes of a file fixture's answer (`success.base64`). */
  def fileBytes(file: JsonObject): Array[Byte] = java.util.Base64.getDecoder.decode(str(file, "success", "base64"))

  def successBody(id: String): Json = at(operation(id), "success", "body").get

  def envelope(code: String, context: Json = Json.obj()): Json =
    Json.obj("code" -> Json.fromString(code), "context" -> context, "error" -> Json.fromString(s"$code!"), "request_id" -> Json.fromString("REQ"))
}

/** A local mock of the Myle API (the JDK's HttpServer on 127.0.0.1): it answers each operation of examples.json, or
  * what the test's handler says. The handler gets the request and its attempt number (1 for the first request of a
  * method and path since `on`).
  */
final class MockApi {
  private val server = HttpServer.create(new InetSocketAddress("127.0.0.1", 0), 0)
  private val pool = Executors.newCachedThreadPool()
  val received = new CopyOnWriteArrayList[Received]()
  @volatile private var handler: (Received, Int) => Option[Reply] = (_, _) => None

  server.setExecutor(pool)
  server.createContext("/", (exchange: HttpExchange) => handle(exchange))
  server.start()

  val url: String = s"http://127.0.0.1:${server.getAddress.getPort}"

  def on(h: (Received, Int) => Option[Reply]): Unit = {
    handler = h
    received.clear()
  }

  def reset(): Unit = on((_, _) => None)

  def requests: List[Received] = received.asScala.toList

  def stop(): Unit = {
    server.stop(0)
    pool.shutdownNow()
    ()
  }

  private def handle(exchange: HttpExchange): Unit = {
    try {
      val uri = exchange.getRequestURI
      val query = Option(uri.getRawQuery).toList.flatMap(_.split('&').toList).filter(_.nonEmpty).map { kv =>
        val (k, v) = kv.span(_ != '=')
        decode(k) -> decode(v.drop(1))
      }
      val headers = exchange.getRequestHeaders.asScala.map { case (k, vs) => k.toLowerCase -> vs.asScala.mkString(", ") }.toMap
      val body = exchange.getRequestBody.readAllBytes()
      val r = Received(exchange.getRequestMethod, uri.getRawPath, query, headers, body)
      received.add(r)
      val attempt = requests.count(x => x.method == r.method && x.path == r.path)
      handler(r, attempt) match {
        case Some(Drop) =>
          exchange.sendResponseHeaders(200, 1000)
          exchange.getResponseBody.write("{".getBytes(StandardCharsets.UTF_8))
          exchange.getResponseBody.flush()
          exchange.close()
        case Some(Slow(ms)) =>
          Thread.sleep(ms)
          send(exchange, fixture(r))
        case Some(reply) => send(exchange, reply)
        case None        => send(exchange, fixture(r))
      }
    } catch {
      case _: Throwable => exchange.close()
    }
  }

  private def decode(s: String): String = URLDecoder.decode(s, StandardCharsets.UTF_8)

  private def send(exchange: HttpExchange, reply: Reply): Unit = {
    val (status, headers, bytes) = reply match {
      case Answer(s, h, b) =>
        val extra = if (b.isDefined) Map("Content-Type" -> "application/json") else Map.empty[String, String]
        (s, extra ++ h, b.map(_.noSpaces.getBytes(StandardCharsets.UTF_8)).getOrElse(Array.emptyByteArray))
      case Bytes(s, h, b) => (s, h, b)
      case _              => (500, Map.empty[String, String], Array.emptyByteArray)
    }
    val h = exchange.getResponseHeaders
    (Map("Myle-Request-Id" -> Fixtures.requestId) ++ headers).foreach { case (k, v) => h.set(k, v) }
    if (bytes.isEmpty) exchange.sendResponseHeaders(status, -1)
    else {
      exchange.sendResponseHeaders(status, bytes.length.toLong)
      exchange.getResponseBody.write(bytes)
    }
    exchange.close()
  }

  private def matches(o: JsonObject, r: Received): Boolean =
    Fixtures.str(o, "method") == r.method && Fixtures.concretePath(o) == r.path

  private def fixture(r: Received): Reply =
    Fixtures.files.find(f => matches(f, r) && r.header("accept").contains(Fixtures.str(f, "accept"))) match {
      case Some(f) =>
        val status = Fixtures.at(f, "success", "status").flatMap(_.asNumber).flatMap(_.toInt).get
        val headers = Fixtures.at(f, "success", "headers").flatMap(_.as[Map[String, String]].toOption).getOrElse(Map.empty)
        Bytes(status, headers, Fixtures.fileBytes(f))
      case None =>
        Fixtures.operations.find(op => matches(op, r)) match {
          case Some(op) =>
            val status = Fixtures.at(op, "success", "status").flatMap(_.asNumber).flatMap(_.toInt).get
            val headers = Fixtures.at(op, "success", "headers").flatMap(_.as[Map[String, String]].toOption).getOrElse(Map.empty)
            Answer(status, headers, Fixtures.at(op, "success", "body"))
          case None => Answer(404, body = Some(Fixtures.envelope("core.not-found")))
        }
    }
}
