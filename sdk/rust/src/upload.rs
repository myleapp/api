// Copied by sdk/generator from sdk/generator/templates/rust/src/upload.rs: edit the template.

//! File uploads: the `multipart/form-data` body of a call that sends a file (RFC 7578), written by hand so the SDK
//! needs no extra dependency. The file is read into memory: a call is retried with the same bytes.

use std::path::Path;

/// A file to send: its bytes, and optionally its name and media type.
///
/// ```
/// let from_memory = myle::FileUpload::from_bytes(b"%PDF-1.7 ...".to_vec()).file_name("quote.pdf");
/// let from_a_vec: myle::FileUpload = vec![1u8, 2, 3].into();
/// # let _ = (from_memory, from_a_vec);
/// ```
#[derive(Clone)]
pub struct FileUpload {
    bytes: Vec<u8>,
    file_name: Option<String>,
    content_type: Option<String>,
}

impl std::fmt::Debug for FileUpload {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FileUpload")
            .field("len", &self.bytes.len())
            .field("file_name", &self.file_name)
            .field("content_type", &self.content_type)
            .finish()
    }
}

impl FileUpload {
    /// A file held in memory.
    pub fn from_bytes(bytes: impl Into<Vec<u8>>) -> Self {
        Self { bytes: bytes.into(), file_name: None, content_type: None }
    }

    /// A file read from disk now; its name is the path's last component.
    ///
    /// # Errors
    ///
    /// The I/O error of reading the file.
    pub fn from_path(path: impl AsRef<Path>) -> std::io::Result<Self> {
        let path = path.as_ref();
        let bytes = std::fs::read(path)?;
        let file_name = path.file_name().map(|n| n.to_string_lossy().into_owned());
        Ok(Self { bytes, file_name, content_type: None })
    }

    /// The name the file part carries (a `filename` the call sets itself takes precedence).
    pub fn file_name(mut self, name: impl Into<String>) -> Self {
        self.file_name = Some(name.into());
        self
    }

    /// The media type of the file part (`application/octet-stream` when not given).
    pub fn content_type(mut self, content_type: impl Into<String>) -> Self {
        self.content_type = Some(content_type.into());
        self
    }

    /// The file's bytes.
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
}

impl From<Vec<u8>> for FileUpload {
    fn from(bytes: Vec<u8>) -> Self {
        Self::from_bytes(bytes)
    }
}

impl From<&[u8]> for FileUpload {
    fn from(bytes: &[u8]) -> Self {
        Self::from_bytes(bytes)
    }
}

/// A header parameter's value, quoted: a double quote, CR and LF are percent-encoded (the HTML form encoding).
fn quoted(value: &str) -> String {
    value.replace('"', "%22").replace('\r', "%0D").replace('\n', "%0A")
}

/// The body of a `multipart/form-data` request: the Content-Type header value (with the boundary) and the bytes.
/// The text `fields` come first, then the file part named `file_field`; the part's file name is the `filename` field
/// when there is one, else the file's own name, else `file`.
pub(crate) fn encode(file_field: &str, file: &FileUpload, fields: &[(String, String)]) -> (String, Vec<u8>) {
    // A boundary that does not occur in the content: random, and checked.
    let boundary = loop {
        let candidate = format!("----myle-{}", uuid::Uuid::new_v4().simple());
        let needle = candidate.as_bytes();
        let clash = file.bytes.windows(needle.len()).any(|w| w == needle)
            || fields.iter().any(|(_, v)| v.contains(&candidate));
        if !clash {
            break candidate;
        }
    };
    let mut body = Vec::with_capacity(file.bytes.len() + 512);
    for (name, value) in fields {
        body.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{}\"\r\n\r\n", quoted(name)).as_bytes());
        body.extend_from_slice(value.as_bytes());
        body.extend_from_slice(b"\r\n");
    }
    let file_name = fields
        .iter()
        .find(|(n, _)| n == "filename")
        .map(|(_, v)| v.as_str())
        .or(file.file_name.as_deref())
        .unwrap_or("file");
    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"{}\"; filename=\"{}\"\r\nContent-Type: {}\r\n\r\n",
            quoted(file_field),
            quoted(file_name),
            file.content_type.as_deref().unwrap_or("application/octet-stream"),
        )
        .as_bytes(),
    );
    body.extend_from_slice(&file.bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    (format!("multipart/form-data; boundary={boundary}"), body)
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
        let file = FileUpload::from_bytes(bytes.clone()).file_name("a \"b\".bin");
        let (content_type, body) = encode("file", &file, &[("ttlSeconds".into(), "60".into())]);
        let boundary = content_type.strip_prefix("multipart/form-data; boundary=").unwrap();
        assert!(body.starts_with(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"ttlSeconds\"\r\n\r\n60\r\n").as_bytes()));
        assert!(find(&body, b"name=\"file\"; filename=\"a %22b%22.bin\"\r\nContent-Type: application/octet-stream\r\n\r\n").is_some());
        let tail = format!("\r\n--{boundary}--\r\n");
        assert!(body.ends_with(tail.as_bytes()));
        let start = find(&body, b"\r\n\r\n\x00").unwrap() + 4;
        assert_eq!(&body[start..body.len() - tail.len()], &bytes[..]);
    }

    #[test]
    fn the_filename_field_names_the_part() {
        let file = FileUpload::from_bytes(vec![1]).file_name("own.bin");
        let (_, body) = encode("file", &file, &[("filename".into(), "given.pdf".into())]);
        assert!(find(&body, b"filename=\"given.pdf\"").is_some());
        assert!(find(&body, b"own.bin").is_none());
    }
}
