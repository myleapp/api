package fr.myleapp.myle

import java.nio.charset.StandardCharsets
import java.nio.file.Files
import java.util.Base64

import io.circe.JsonObject

import scala.concurrent.ExecutionContext.Implicits.global

/** The parts of a received `multipart/form-data` body: (name, file name, media type, bytes). */
object UploadSuite extends munit.Assertions {
  final case class Part(name: String, filename: Option[String], contentType: Option[String], data: Array[Byte])

  private def indexOf(hay: Array[Byte], needle: Array[Byte], from: Int): Int = {
    var i = from
    while (i + needle.length <= hay.length) {
      if (java.util.Arrays.equals(java.util.Arrays.copyOfRange(hay, i, i + needle.length), needle)) return i
      i += 1
    }
    -1
  }

  def parts(r: Received): List[Part] = {
    val contentType = r.header("content-type").getOrElse(fail("no Content-Type"))
    assert(contentType.startsWith("multipart/form-data; boundary="), contentType)
    val boundary = contentType.substring(contentType.indexOf('=') + 1)
    val delimiter = s"--$boundary".getBytes(StandardCharsets.UTF_8)
    val next = s"\r\n--$boundary".getBytes(StandardCharsets.UTF_8)
    val crlf2 = "\r\n\r\n".getBytes(StandardCharsets.UTF_8)
    val out = List.newBuilder[Part]
    var at = indexOf(r.body, delimiter, 0)
    var more = true
    while (more) {
      val after = at + delimiter.length
      if (r.body(after) == '-'.toByte) more = false
      else {
        val head = after + 2
        val headEnd = indexOf(r.body, crlf2, head)
        val headers = new String(r.body, head, headEnd - head, StandardCharsets.UTF_8).split("\r\n").toList
        val end = indexOf(r.body, next, headEnd + 4)
        val data = java.util.Arrays.copyOfRange(r.body, headEnd + 4, end)
        val disposition = headers.find(_.startsWith("Content-Disposition:")).getOrElse("")
        // `name="` also matches inside `filename="`: look for it after a `; `.
        val partName = """; name="([^"]*)"""".r.findFirstMatchIn(disposition).map(_.group(1)).getOrElse("")
        out += Part(partName, """filename="([^"]*)"""".r.findFirstMatchIn(disposition).map(_.group(1)), headers.find(_.startsWith("Content-Type:")).map(_.drop(14)), data)
        at = end + 2
      }
    }
    out.result()
  }

  private def text(json: io.circe.Json): String = json.asString.getOrElse(json.noSpaces)

  def assertUpload(r: Received, op: JsonObject): Unit = {
    val upload = Fixtures.at(op, "upload").get.asObject.get
    val fields = Fixtures.at(upload, "fields").flatMap(_.asObject).get
    val bytes = Base64.getDecoder.decode(Fixtures.str(upload, "base64"))
    val sent = parts(r)
    assertEquals(sent.size, fields.size + 1)
    sent.foreach { p =>
      if (p.name == Fixtures.str(upload, "fileField")) {
        assert(java.util.Arrays.equals(p.data, bytes), "the file bytes")
        assertEquals(p.filename, Some(Fixtures.str(upload, "filename")))
        assertEquals(p.contentType, Some("application/octet-stream"))
      } else {
        assertEquals(new String(p.data, StandardCharsets.UTF_8), text(fields(p.name).getOrElse(fail(s"unexpected part ${p.name}"))))
        assertEquals(p.filename, None)
      }
    }
  }
}

class UploadSuite extends munit.FunSuite {
  import Fixtures._
  import UploadSuite.{parts => partsOf}

  private val mock = new MockApi
  override def afterAll(): Unit = mock.stop()
  override def beforeEach(context: BeforeEach): Unit = mock.reset()

  private def client(retries: Int = 0) =
    MyleClient(MyleConfig(apiKey = Some("test-key"), baseUrl = Some(mock.url), maxRetries = retries, onDeprecation = None))

  private val uploads = operations.filter(at(_, "upload").isDefined)

  private def fileOf(r: Received, op: JsonObject) =
    partsOf(r).find(_.name == str(at(op, "upload").get.asObject.get, "fileField")).get

  uploads.foreach { op =>
    val id = str(op, "id")
    val bytes = Base64.getDecoder.decode(str(at(op, "upload").get.asObject.get, "base64"))

    test(s"$id: every kind of file sends the same bytes") {
      val dir = Files.createTempDirectory("myle-upload")
      val path = dir.resolve("from-disk.bin")
      Files.write(path, bytes)
      val kinds = List(
        "path" -> (FileUpload.fromPath(path), "from-disk.bin"),
        "bytes" -> (FileUpload.fromBytes(bytes, Some("given.bin")), "given.bin"),
        "nameless bytes" -> (FileUpload.fromBytes(bytes), "file"),
        "stream" -> (FileUpload.fromStream(new java.io.ByteArrayInputStream(bytes), Some("s.bin")), "s.bin")
      )
      kinds.foreach { case (kind, (file, _)) =>
        mock.reset()
        FixtureCalls.uploads(id)(client(), file)
        val sent = fileOf(mock.requests.head, op)
        assert(java.util.Arrays.equals(sent.data, bytes), kind)
        // The fixture's `filename` field names the part when the call gives one: it wins over the file's own name.
        assertEquals(sent.filename, Some(str(at(op, "upload").get.asObject.get, "filename")), kind)
      }
    }

    test(s"$id: a retry sends the same bytes and the same Idempotency-Key") {
      mock.on((_, attempt) =>
        if (attempt == 1) Some(Answer(503, body = Some(envelope("core.unavailable")))) else None
      )
      val file = FileUpload.fromStream(new java.io.ByteArrayInputStream(bytes), Some("r.bin"))
      FixtureCalls.uploads(id)(client(retries = 1), file)
      val sent = mock.requests
      assertEquals(sent.size, 2)
      assertEquals(sent(0).header("idempotency-key"), sent(1).header("idempotency-key"))
      sent.foreach(r => assert(java.util.Arrays.equals(fileOf(r, op).data, bytes)))
    }
  }

  test("the Future client sends the same upload") {
    uploads.foreach { op =>
      mock.reset()
      val c = MyleClient.future(MyleConfig(apiKey = Some("test-key"), baseUrl = Some(mock.url), maxRetries = 0, onDeprecation = None))
      scala.concurrent.Await.result(FixtureCalls.future(str(op, "id"))(c), scala.concurrent.duration.Duration(30, "s"))
      UploadSuite.assertUpload(mock.requests.head, op)
    }
  }
}
