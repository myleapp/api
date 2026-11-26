// Copied by sdk/generator from sdk/generator/templates/java/src/main/java/fr/myleapp/myle/FileDownload.java: edit the template.
package fr.myleapp.myle;

import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.UncheckedIOException;
import java.nio.ByteBuffer;
import java.nio.charset.CharacterCodingException;
import java.nio.charset.Charset;
import java.nio.charset.CharsetDecoder;
import java.nio.charset.CodingErrorAction;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/**
 * A file a call answered ({@code invoices().downloadPdf(…)}): its bytes as received (never decoded), its name, its
 * media type and the response it came in. Like the members of a resource, an absent {@link #filename()} is
 * {@code null}.
 *
 * <pre>{@code
 * FileDownload pdf = client.organization("organization_…").invoices().downloadPdf("invoice_…");
 * pdf.save(Path.of(pdf.filename() != null ? pdf.filename() : "invoice.pdf"));
 * }</pre>
 */
public final class FileDownload {
    private static final Pattern EXTENDED =
            Pattern.compile("filename\\*\\s*=\\s*([^']*)'[^']*'([^;]+)", Pattern.CASE_INSENSITIVE);
    private static final Pattern PLAIN =
            Pattern.compile("filename\\s*=\\s*(?:\"((?:[^\"\\\\]|\\\\.)*)\"|([^;]+))", Pattern.CASE_INSENSITIVE);

    private final byte[] data;
    private final String filename;
    private final String contentType;
    private final ResponseInfo lastResponse;

    FileDownload(byte[] data, String filename, String contentType, ResponseInfo lastResponse) {
        this.data = data;
        this.filename = filename;
        this.contentType = contentType;
        this.lastResponse = lastResponse;
    }

    /**
     * The file's bytes, exactly as received.
     *
     * @return a copy of the bytes
     */
    public byte[] data() {
        return data.clone();
    }

    /**
     * The file's size in bytes.
     *
     * @return the size
     */
    public int size() {
        return data.length;
    }

    /**
     * The file's name, from {@code Content-Disposition} ({@code F-2026-0001.pdf}): {@code filename*=UTF-8''…} first,
     * else {@code filename}, cut to its last path segment so that it never names another directory.
     *
     * @return the file name, or {@code null} when the API sent none
     */
    public String filename() {
        return filename;
    }

    /**
     * Its media type, from {@code Content-Type} ({@code application/pdf}).
     *
     * @return the media type
     */
    public String contentType() {
        return contentType;
    }

    /**
     * The HTTP response the file came in (status, headers, request id).
     *
     * @return the response
     */
    public ResponseInfo lastResponse() {
        return lastResponse;
    }

    /**
     * Writes the bytes to {@code path}, replacing the file.
     *
     * @param path where to write
     * @return the path
     * @throws UncheckedIOException when the file cannot be written
     */
    public Path save(Path path) {
        try {
            return Files.write(path, data);
        } catch (IOException e) {
            throw new UncheckedIOException(e);
        }
    }

    @Override
    public String toString() {
        return "FileDownload[filename=" + filename + ", contentType=" + contentType + ", size=" + data.length + "]";
    }

    /**
     * The file name of a {@code Content-Disposition} header (RFC 6266): {@code filename*=charset''…} (RFC 5987,
     * percent-decoded) when sent, else {@code filename} (quoted, or a bare token); only the last path segment is kept.
     */
    static String filenameOf(String disposition) {
        if (disposition == null) {
            return null;
        }
        String name = null;
        Matcher extended = EXTENDED.matcher(disposition);
        if (extended.find()) {
            String charset = extended.group(1).trim();
            try {
                name = percentDecode(extended.group(2).trim(), charset.isEmpty() ? StandardCharsets.UTF_8
                        : Charset.forName(charset));
            } catch (IllegalArgumentException e) {
                name = null; // a malformed escape or an unknown charset: filename= instead
            }
        }
        if (name == null) {
            Matcher plain = PLAIN.matcher(disposition);
            if (plain.find()) {
                name = plain.group(1) != null ? plain.group(1).replaceAll("\\\\(.)", "$1") : plain.group(2).trim();
            }
        }
        if (name == null) {
            return null;
        }
        String[] segments = name.split("[\\\\/]", -1);
        String base = segments[segments.length - 1].trim();
        return base.isEmpty() || base.equals(".") || base.equals("..") ? null : base;
    }

    private static String percentDecode(String s, Charset charset) {
        ByteArrayOutputStream out = new ByteArrayOutputStream();
        for (int i = 0; i < s.length(); i++) {
            char c = s.charAt(i);
            if (c == '%') {
                if (i + 2 >= s.length()) {
                    throw new IllegalArgumentException("a truncated escape");
                }
                out.write(Integer.parseInt(s.substring(i + 1, i + 3), 16));
                i += 2;
            } else {
                byte[] bytes = String.valueOf(c).getBytes(StandardCharsets.UTF_8);
                out.write(bytes, 0, bytes.length);
            }
        }
        CharsetDecoder decoder = charset.newDecoder()
                .onMalformedInput(CodingErrorAction.REPORT)
                .onUnmappableCharacter(CodingErrorAction.REPORT);
        try {
            return decoder.decode(ByteBuffer.wrap(out.toByteArray())).toString();
        } catch (CharacterCodingException e) {
            throw new IllegalArgumentException(e);
        }
    }
}
