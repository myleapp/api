// Copied by sdk/generator from sdk/generator/templates/csharp/Core/Upload.cs: edit the template.

#nullable enable

using System;
using System.Collections.Generic;
using System.IO;
using System.Text;
using System.Threading;
using System.Threading.Tasks;

namespace Myle;

/// <summary>
/// A file to send: the <c>File</c> member of the parameters of an operation that receives one. Build it from a path,
/// bytes or a stream; its content is read once, when the call is made, and kept in memory (a retry sends the same
/// bytes).
/// </summary>
/// <example>
/// <code>
/// FileUpload.FromPath("report.pdf");
/// FileUpload.FromBytes(bytes, "report.pdf", "application/pdf");
/// FileUpload.FromStream(stream, "report.pdf");
/// </code>
/// </example>
public sealed class FileUpload
{
    private readonly string? _path;
    private readonly Stream? _stream;
    private byte[]? _bytes;

    private FileUpload(string? path, byte[]? bytes, Stream? stream, string? name, string? contentType)
    {
        _path = path;
        _bytes = bytes;
        _stream = stream;
        Name = name;
        ContentType = contentType;
    }

    /// <summary>The file's name, or null.</summary>
    public string? Name { get; }

    /// <summary>The media type of the file part, or null for <c>application/octet-stream</c>.</summary>
    public string? ContentType { get; }

    /// <summary>A file read from disk when the call is made; its name is the path's last element.</summary>
    public static FileUpload FromPath(string path, string? contentType = null) =>
        new(path ?? throw new ArgumentNullException(nameof(path)), null, null, Path.GetFileName(path), contentType);

    /// <summary>A file held in memory (a <c>Filename</c> given to the call wins over <paramref name="name"/>).</summary>
    public static FileUpload FromBytes(byte[] bytes, string? name = null, string? contentType = null) =>
        new(null, bytes ?? throw new ArgumentNullException(nameof(bytes)), null, name, contentType);

    /// <summary>A file read from a stream, to its end, when the call is made (the stream is not closed).</summary>
    public static FileUpload FromStream(Stream stream, string? name = null, string? contentType = null) =>
        new(null, null, stream ?? throw new ArgumentNullException(nameof(stream)), name, contentType);

    internal async Task<byte[]> ReadAsync(CancellationToken cancellationToken)
    {
        if (_bytes is not null) return _bytes;
        if (_path is not null)
        {
            _bytes = await File.ReadAllBytesAsync(_path, cancellationToken).ConfigureAwait(false);
        }
        else
        {
            using var buffer = new MemoryStream();
            await _stream!.CopyToAsync(buffer, cancellationToken).ConfigureAwait(false);
            _bytes = buffer.ToArray();
        }
        return _bytes;
    }
}

/// <summary>The body of a request that sends a file, and its <c>Content-Type</c> (the boundary included).</summary>
internal sealed record MultipartBody(string ContentType, byte[] Bytes);

/// <summary>The parameters of an operation that receives a file: they write their own <c>multipart/form-data</c> body.</summary>
internal interface IMultipartForm
{
    Task<MultipartBody> BuildAsync(CancellationToken cancellationToken);
}

/// <summary>The <c>multipart/form-data</c> encoding (RFC 7578).</summary>
internal static class Multipart
{
    private static string Quoted(string value) => value.Replace("\"", "%22").Replace("\r", "%0D").Replace("\n", "%0A");

    private static bool Contains(byte[] haystack, byte[] needle)
    {
        return haystack.AsSpan().IndexOf(needle) >= 0;
    }

    /// <summary>
    /// The text fields, then the file as the <paramref name="fileField"/> part. The part's file name is the
    /// <c>filename</c> field when given, else the file's own name, else <c>file</c>.
    /// </summary>
    public static async Task<MultipartBody> EncodeAsync(
        string fileField, FileUpload? file, IReadOnlyList<KeyValuePair<string, string>> fields, CancellationToken cancellationToken)
    {
        if (file is null) throw new MyleException("The file is required.");
        var content = await file.ReadAsync(cancellationToken).ConfigureAwait(false);
        string boundary;
        do
        {
            boundary = "----myle-" + Guid.NewGuid().ToString("N");
        } while (Contains(content, Encoding.UTF8.GetBytes(boundary)));
        using var body = new MemoryStream(content.Length + 512);
        void Write(string text) => body.Write(Encoding.UTF8.GetBytes(text));
        var name = file.Name;
        foreach (var (key, value) in fields)
        {
            Write($"--{boundary}\r\nContent-Disposition: form-data; name=\"{Quoted(key)}\"\r\n\r\n{value}\r\n");
            if (key == "filename" && value.Length > 0) name = value;
        }
        Write($"--{boundary}\r\nContent-Disposition: form-data; name=\"{Quoted(fileField)}\"; filename=\"{Quoted(string.IsNullOrEmpty(name) ? "file" : name)}\"\r\n"
            + $"Content-Type: {file.ContentType ?? "application/octet-stream"}\r\n\r\n");
        body.Write(content);
        Write($"\r\n--{boundary}--\r\n");
        return new MultipartBody($"multipart/form-data; boundary={boundary}", body.ToArray());
    }
}
