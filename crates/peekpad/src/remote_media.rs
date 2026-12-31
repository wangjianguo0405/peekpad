//! 外链图片的远程抓取：在后台线程调用系统 curl 下载 `http(s)` 图片到内存。

use std::process::Command;

use peekpad_core::excel::{MediaImage, image_mime};

const MAX_REMOTE_BYTES: usize = 64 * 1024 * 1024;

pub fn is_remote_url(url: &str) -> bool {
    let trimmed = url.trim();
    if trimmed.is_empty()
        || trimmed
            .chars()
            .any(|ch| ch.is_control() || ch.is_whitespace())
    {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

/// 同步下载一张远程图片（调用方在后台线程执行）；失败、超限或内容不是图片时返回 None。
pub fn fetch_image_blocking(url: &str) -> Option<MediaImage> {
    if !is_remote_url(url) {
        return None;
    }
    let mut command = Command::new("curl");
    command.args([
        "-fsSL",
        "--max-time",
        "15",
        "--max-filesize",
        "52428800",
        "-H",
        "User-Agent: Peekpad",
        "--",
        url.trim(),
    ]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let output = command.output().ok()?;
    if !output.status.success() {
        return None;
    }
    let bytes = output.stdout;
    if bytes.is_empty() || bytes.len() > MAX_REMOTE_BYTES {
        return None;
    }
    let mime = image_mime(&bytes)?;
    Some(MediaImage::new(mime, bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_http_urls_are_fetched() {
        assert!(is_remote_url("https://example.com/pic.png"));
        assert!(is_remote_url("HTTP://example.com/a.png"));
        assert!(!is_remote_url("file:///C:/pic.png"));
        assert!(!is_remote_url("C:\\pic.png"));
        assert!(!is_remote_url("https://example.com/a b.png"));
        assert!(!is_remote_url(""));
        assert!(fetch_image_blocking("file:///C:/pic.png").is_none());
    }

    #[test]
    fn fetches_a_remote_picture_from_a_local_http_server() {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        let png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 1, 2, 3, 4];
        let body = png.clone();
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            let mut request = [0u8; 1024];
            let _ = stream.read(&mut request);
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            stream.write_all(head.as_bytes()).unwrap();
            stream.write_all(&body).unwrap();
        });
        let fetched = fetch_image_blocking(&format!("http://{addr}/pic.png"))
            .expect("curl should fetch the image");
        server.join().unwrap();
        assert_eq!(fetched.mime, "image/png");
        assert_eq!(fetched.bytes, png);
    }
}
