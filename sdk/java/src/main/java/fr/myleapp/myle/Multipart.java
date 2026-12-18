// Copied by sdk/generator from sdk/generator/templates/java/src/main/java/fr/myleapp/myle/Multipart.java: edit the template.
package fr.myleapp.myle;

import java.io.ByteArrayOutputStream;
import java.nio.charset.StandardCharsets;
import java.util.List;
import java.util.Map;
import java.util.UUID;

/** The {@code multipart/form-data} body of a call that sends a file (RFC 7578). */
final class Multipart {
    /** The body and its {@code Content-Type} (the boundary included). */
    record Body(String contentType, byte[] bytes) {}

    private Multipart() {}

    private static String quoted(String value) {
        return value.replace("\"", "%22").replace("\r", "%0D").replace("\n", "%0A");
    }

    private static boolean contains(byte[] hay, byte[] needle) {
        outer:
        for (int i = 0; i + needle.length <= hay.length; i++) {
            for (int j = 0; j < needle.length; j++) {
                if (hay[i + j] != needle[j]) {
                    continue outer;
                }
            }
            return true;
        }
        return false;
    }

    /**
     * The text fields, then the file as the {@code fileField} part. The part's file name is the {@code filename} field
     * when given, else the file's own name, else {@code file}.
     */
    static Body encode(String fileField, FileUpload file, Map<String, List<String>> form) {
        byte[] content = file.read();
        String boundary;
        do {
            boundary = "----myle-" + UUID.randomUUID().toString().replace("-", "");
        } while (contains(content, boundary.getBytes(StandardCharsets.UTF_8)));
        ByteArrayOutputStream out = new ByteArrayOutputStream(content.length + 512);
        String name = file.name();
        for (Map.Entry<String, List<String>> field : form.entrySet()) {
            for (String value : field.getValue()) {
                write(out, "--" + boundary + "\r\nContent-Disposition: form-data; name=\"" + quoted(field.getKey())
                        + "\"\r\n\r\n" + value + "\r\n");
                if (field.getKey().equals("filename") && !value.isEmpty()) {
                    name = value;
                }
            }
        }
        write(out, "--" + boundary + "\r\nContent-Disposition: form-data; name=\"" + quoted(fileField) + "\"; filename=\""
                + quoted(name == null || name.isEmpty() ? "file" : name) + "\"\r\nContent-Type: "
                + (file.contentType() == null ? "application/octet-stream" : file.contentType()) + "\r\n\r\n");
        out.writeBytes(content);
        write(out, "\r\n--" + boundary + "--\r\n");
        return new Body("multipart/form-data; boundary=" + boundary, out.toByteArray());
    }

    private static void write(ByteArrayOutputStream out, String text) {
        out.writeBytes(text.getBytes(StandardCharsets.UTF_8));
    }
}
