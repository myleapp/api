// Copied by sdk/generator from sdk/generator/templates/scala/src/main/scala/fr/myleapp/myle/Upload.scala: edit the template.
package fr.myleapp.myle

import java.io.InputStream
import java.nio.file.{Files, Path}

/** A file to send: the `file` member of the parameters of an operation that receives one. Build it from a path, bytes
  * or a stream; its content is read once, when the call is made, and kept in memory (a retry sends the same bytes).
  *
  * {{{
  * FileUpload.fromPath(java.nio.file.Paths.get("report.pdf"))
  * FileUpload.fromBytes(bytes, Some("report.pdf")).withContentType("application/pdf")
  * }}}
  */
final class FileUpload private (load: () => Array[Byte], val name: Option[String], val contentType: Option[String]) {

  /** The content, read on first use. */
  lazy val bytes: Array[Byte] = load()

  /** The same file under another name (a `filename` given to the call wins). */
  def withName(newName: String): FileUpload = new FileUpload(() => bytes, Some(newName), contentType)

  /** The same file with a media type for its part (`application/octet-stream` by default). */
  def withContentType(newType: String): FileUpload = new FileUpload(() => bytes, name, Some(newType))

  override def toString: String = s"FileUpload(${name.getOrElse("?")}, ${contentType.getOrElse("application/octet-stream")})"
}

object FileUpload {

  /** A file read from disk when the call is made; its name is the path's last element. */
  def fromPath(path: Path): FileUpload =
    new FileUpload(() => Files.readAllBytes(path), Option(path.getFileName).map(_.toString), None)

  /** A file held in memory. */
  def fromBytes(bytes: Array[Byte], name: Option[String] = None): FileUpload = new FileUpload(() => bytes, name, None)

  /** A file read from a stream, to its end, when the call is made (the stream is closed). */
  def fromStream(in: InputStream, name: Option[String] = None): FileUpload =
    new FileUpload(() => try in.readAllBytes() finally in.close(), name, None)
}

/** The `multipart/form-data` body of a call that sends a file: the text fields, then the file as the `fileField` part. */
private[myle] final case class MultipartBody(fileField: String, file: FileUpload, fields: List[(String, String)]) {

  /** The file part's name: the `filename` field when the call gives one, else the file's own name, else `file`. */
  def fileName: String =
    fields.collectFirst { case ("filename", v) if v.nonEmpty => v }.orElse(file.name).getOrElse("file")
}
