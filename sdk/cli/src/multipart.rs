// Copied by sdk/generator from sdk/generator/templates/cli/src/multipart.rs: edit the template.

//! The `multipart/form-data` body of an operation that receives a file (`myle expenses import --file ./receipt.pdf`,
//! RFC 7578): the text parts first, then the file part. The file is read into memory before the first attempt, so a
//! retry (same `Idempotency-Key`) sends the same bytes. The media type is guessed from the file's extension.

use std::io::Read;
use std::path::Path;

use crate::invoke::{Failure, Invocation, UploadOp};

/// The media type of a file by its extension (`application/octet-stream` when unknown).
pub fn guess_content_type(name: &str) -> &'static str {
    let extension = Path::new(name).extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase();
    match extension.as_str() {
        "pdf" => "application/pdf",
        "png" => "image/png",
        "jpg" | "jpeg" | "jpe" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "heic" => "image/heic",
        "heif" => "image/heif",
        "avif" => "image/avif",
        "bmp" => "image/bmp",
        "tif" | "tiff" => "image/tiff",
        "svg" => "image/svg+xml",
        "txt" | "text" | "log" => "text/plain",
        "csv" => "text/csv",
        "html" | "htm" => "text/html",
        "json" => "application/json",
        "xml" => "application/xml",
        "zip" => "application/zip",
        "doc" => "application/msword",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xls" => "application/vnd.ms-excel",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "odt" => "application/vnd.oasis.opendocument.text",
        "ods" => "application/vnd.oasis.opendocument.spreadsheet",
        "mp3" => "audio/mpeg",
        "m4a" => "audio/mp4",
        "wav" => "audio/wav",
        "ogg" | "oga" => "audio/ogg",
        "mp4" => "video/mp4",
        "mov" => "video/quicktime",
        _ => "application/octet-stream",
    }
}

/// A header parameter's value, quoted: a double quote, CR and LF are percent-encoded (the HTML form encoding).
fn quoted(value: &str) -> String {
    value.replace('"', "%22").replace('\r', "%0D").replace('\n', "%0A")
}

/// The body: the `Content-Type` header value (with the boundary) and the bytes. The part's file name is the
/// `filename` field when there is one, else `file_name`, else `file`.
pub fn encode(file_field: &str, file_name: Option<&str>, content_type: &str, bytes: &[u8], fields: &[(String, String)]) -> (String, Vec<u8>) {
    // A boundary that does not occur in the content: random, and checked.
    let mut counter = 0u32;
    let boundary = loop {
        let mut seed = [0u8; 16];
        let _ = getrandom::fill(&mut seed);
        let candidate = format!("----myle-{}-{counter}", seed.iter().map(|b| format!("{b:02x}")).collect::<String>());
        let needle = candidate.as_bytes();
        let clash = bytes.windows(needle.len()).any(|w| w == needle) || fields.iter().any(|(_, v)| v.contains(&candidate));
        if !clash {
            break candidate;
        }
        counter += 1;
    };
    let mut body = Vec::with_capacity(bytes.len() + 512);
    for (name, value) in fields {
        body.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{}\"\r\n\r\n", quoted(name)).as_bytes());
        body.extend_from_slice(value.as_bytes());
        body.extend_from_slice(b"\r\n");
    }
    let name = fields.iter().find(|(n, _)| n == "filename").map(|(_, v)| v.as_str()).or(file_name).unwrap_or("file");
    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"{}\"; filename=\"{}\"\r\nContent-Type: {content_type}\r\n\r\n",
            quoted(file_field),
            quoted(name),
        )
        .as_bytes(),
    );
    body.extend_from_slice(bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    (format!("multipart/form-data; boundary={boundary}"), body)
}

/// Reads the file of an upload invocation and builds its body: `(Content-Type, bytes)`.
pub fn prepare(op: &UploadOp, inv: &mut Invocation) -> Result<(String, Vec<u8>), Failure> {
    if !inv.call.data.is_empty() || !inv.body.is_empty() {
        return Err(Failure::local("cli.data", "this command sends a file: its other parts are flags, not -d"));
    }
    let Some(path) = inv.file.clone() else {
        if op.file_required {
            return Err(Failure::local(
                "cli.missing-file",
                format!("`{}` is required: pass --{} <path> to the resource command", op.file_field, op.file_field),
            ));
        }
        let (content_type, body) = encode(op.file_field, None, "application/octet-stream", &[], &inv.form);
        return Ok((content_type, body));
    };
    if let Some(missing) = op.fields.iter().find(|m| m.required && !inv.form.iter().any(|(n, _)| n == m.name)) {
        return Err(Failure::local("cli.missing-member", format!("`{}` is required (--{})", missing.name, kebab(missing.name))));
    }
    let (bytes, file_name) = if path == "-" {
        let mut bytes = Vec::new();
        std::io::stdin().lock().read_to_end(&mut bytes).map_err(|e| Failure::local("cli.file", format!("stdin: {e}")))?;
        (bytes, None)
    } else {
        let bytes = std::fs::read(&path).map_err(|e| Failure::local("cli.file", format!("{path}: {e}")))?;
        (bytes, Path::new(&path).file_name().map(|n| n.to_string_lossy().into_owned()))
    };
    let content_type = match &inv.file_content_type {
        Some(t) => t.clone(),
        None => {
            // The `filename` part names the file too: its extension tells as well as the path's.
            let named = inv.form.iter().find(|(n, _)| n == "filename").map(|(_, v)| v.clone()).or_else(|| file_name.clone());
            let by_path = guess_content_type(&path);
            match named {
                Some(name) if by_path == "application/octet-stream" => guess_content_type(&name),
                _ => by_path,
            }
            .to_string()
        }
    };
    if content_type.contains(['\r', '\n']) {
        return Err(Failure::local("cli.content-type", "--content-type holds a line break"));
    }
    Ok(encode(op.file_field, file_name.as_deref(), &content_type, &bytes, &inv.form))
}

fn kebab(name: &str) -> String {
    let mut out = String::new();
    for (i, c) in name.chars().enumerate() {
        if c.is_ascii_uppercase() {
            if i > 0 {
                out.push('-');
            }
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
        haystack.windows(needle.len()).position(|w| w == needle)
    }

    #[test]
    fn the_file_part_carries_the_bytes_untouched() {
        let bytes = vec![0u8, 255, 254, b'\r', b'\n', b'-', b'-', 128];
        let (content_type, body) = encode("file", Some("a \"b\".bin"), "image/png", &bytes, &[("importId".into(), "x1".into())]);
        let boundary = content_type.strip_prefix("multipart/form-data; boundary=").unwrap();
        assert!(body.starts_with(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"importId\"\r\n\r\nx1\r\n").as_bytes()));
        assert!(find(&body, b"name=\"file\"; filename=\"a %22b%22.bin\"\r\nContent-Type: image/png\r\n\r\n").is_some());
        let tail = format!("\r\n--{boundary}--\r\n");
        assert!(body.ends_with(tail.as_bytes()));
        let start = find(&body, b"\r\n\r\n\x00").unwrap() + 4;
        assert_eq!(&body[start..body.len() - tail.len()], &bytes[..]);
    }

    #[test]
    fn the_filename_part_names_the_file() {
        let (_, body) = encode("file", Some("own.bin"), "application/pdf", &[1], &[("filename".into(), "given.pdf".into())]);
        assert!(find(&body, b"filename=\"given.pdf\"").is_some());
        assert!(find(&body, b"own.bin").is_none());
    }

    #[test]
    fn the_media_type_comes_from_the_extension() {
        assert_eq!(guess_content_type("facture.PDF"), "application/pdf");
        assert_eq!(guess_content_type("/tmp/a.b/ticket.jpeg"), "image/jpeg");
        assert_eq!(guess_content_type("noextension"), "application/octet-stream");
    }
}
