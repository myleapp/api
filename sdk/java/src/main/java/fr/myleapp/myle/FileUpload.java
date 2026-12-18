// Copied by sdk/generator from sdk/generator/templates/java/src/main/java/fr/myleapp/myle/FileUpload.java: edit the template.
package fr.myleapp.myle;

import java.io.IOException;
import java.io.InputStream;
import java.io.UncheckedIOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Objects;

/**
 * A file to send: the value of the {@code file} member of the parameters of an operation that receives one. Build it
 * from a path, bytes or a stream; its content is read once, when the call is made, and kept in memory (a retry sends
 * the same bytes).
 *
 * <pre>{@code
 * FileUpload report = FileUpload.of(Path.of("report.pdf"));
 * FileUpload bytes = FileUpload.of(data, "report.pdf").contentType("application/pdf");
 * }</pre>
 */
public final class FileUpload {
    private final Path path;
    private final String name;
    private final String contentType;
    private final InputStream stream;
    private byte[] data;

    private FileUpload(Path path, String name, String contentType, InputStream stream, byte[] data) {
        this.path = path;
        this.name = name;
        this.contentType = contentType;
        this.stream = stream;
        this.data = data;
    }

    /**
     * A file read from disk when the call is made; its name is the path's last element.
     *
     * @param path the file
     * @return the upload
     */
    public static FileUpload of(Path path) {
        Objects.requireNonNull(path, "path");
        Path last = path.getFileName();
        return new FileUpload(path, last == null ? null : last.toString(), null, null, null);
    }

    /**
     * A file held in memory.
     *
     * @param data the bytes (not copied: do not change them before the call)
     * @param name the file's name, or {@code null} for {@code file} (a {@code filename} given to the call wins)
     * @return the upload
     */
    public static FileUpload of(byte[] data, String name) {
        return new FileUpload(null, name, null, null, Objects.requireNonNull(data, "data"));
    }

    /**
     * A file read from a stream, to its end, when the call is made (the stream is closed).
     *
     * @param in the bytes
     * @param name the file's name, or {@code null} for {@code file} (a {@code filename} given to the call wins)
     * @return the upload
     */
    public static FileUpload of(InputStream in, String name) {
        return new FileUpload(null, name, null, Objects.requireNonNull(in, "in"), null);
    }

    /**
     * The same file with a media type for its part ({@code application/octet-stream} by default).
     *
     * @param contentType the media type
     * @return the upload
     */
    public FileUpload contentType(String contentType) {
        return new FileUpload(path, name, contentType, stream, data);
    }

    String name() {
        return name;
    }

    String contentType() {
        return contentType;
    }

    /** The content, read on the first call. */
    synchronized byte[] read() {
        if (data == null) {
            try {
                if (path != null) {
                    data = Files.readAllBytes(path);
                } else {
                    try (InputStream in = stream) {
                        data = in.readAllBytes();
                    }
                }
            } catch (IOException e) {
                throw new UncheckedIOException("The file cannot be read", e);
            }
        }
        return data;
    }
}
