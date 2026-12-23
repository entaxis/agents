//! The CLI's loopback traffic terminates here. No headers, query string or
//! authority from the client cross the private gateway boundary.
use super::{BufRead, BufReader, Duration, Read, Result, UnixStream, Write};
use crate::native::RelayReply;

const MAX_HEADERS: u64 = 32768;

pub(super) fn request(stream: &mut UnixStream) -> Result<Option<(String, Vec<u8>)>> {
    stream
        .set_read_timeout(Some(Duration::from_secs(3)))
        .map_err(|_| "vendor-timeout")?;
    stream
        .set_write_timeout(Some(Duration::from_secs(3)))
        .map_err(|_| "vendor-timeout")?;
    let mut input = BufReader::new(&mut *stream);
    let mut headers = (&mut input).take(MAX_HEADERS);
    let mut line = String::new();
    if headers.read_line(&mut line).map_err(|_| "bad-http")? == 0 {
        return Ok(None);
    }
    let mut first = line.split_ascii_whitespace();
    let post = first.next() == Some("POST");
    let target = first.next().ok_or("bad-http")?;
    let path = target.split('?').next().ok_or("bad-http")?.to_owned();
    if first.next() != Some("HTTP/1.1") || first.next().is_some() {
        return Err("bad-http".into());
    }
    let mut size = None;
    loop {
        line.clear();
        headers.read_line(&mut line).map_err(|_| "bad-http")?;
        if line == "\r\n" {
            break;
        }
        let (key, value) = line.split_once(':').ok_or("bad-http")?;
        if key.eq_ignore_ascii_case("transfer-encoding") {
            return Err("bad-http".into());
        }
        if key.eq_ignore_ascii_case("content-length") {
            if size.is_some() {
                return Err("bad-http".into());
            }
            let n = value.trim().parse::<usize>().map_err(|_| "bad-http")?;
            if n > 1024 * 1024 {
                return Err("vendor-request-too-large".into());
            }
            size = Some(n);
        }
    }
    if !post || !matches!(path.as_str(), "/v1/messages" | "/v1/responses") {
        stream
            .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .map_err(|_| "vendor-disconnected")?;
        return Ok(None);
    }
    let mut body = vec![0; size.ok_or("missing-length")?];
    input.read_exact(&mut body).map_err(|_| "bad-http")?;
    Ok(Some((path, body)))
}

pub(super) fn answer(stream: &mut UnixStream, reply: &RelayReply) -> Result<()> {
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        reply.content_type,
        reply.body.len()
    )
    .and_then(|_| stream.write_all(&reply.body))
    .map_err(|_| "vendor-disconnected".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(data: &[u8]) -> Result<Option<(String, Vec<u8>)>> {
        let (mut client, mut server) = UnixStream::pair().unwrap();
        client.write_all(data).unwrap();
        client.shutdown(std::net::Shutdown::Write).unwrap();
        request(&mut server)
    }

    #[test]
    fn only_a_bounded_body_crosses_the_boundary() {
        let parsed = read(b"POST /v1/messages?beta=true HTTP/1.1\r\nHost: example.invalid\r\nContent-Length: 2\r\n\r\n{}").unwrap();
        assert_eq!(parsed, Some(("/v1/messages".into(), b"{}".to_vec())));
        assert!(read(b"GET /profile HTTP/1.1\r\n\r\n").unwrap().is_none());
        for headers in [
            "Content-Length: 4\r\nContent-Length: 2",
            "Transfer-Encoding: chunked",
            "Content-Length: 1048577",
            "Content-Length: 5",
        ] {
            assert!(
                read(format!("POST /v1/responses HTTP/1.1\r\n{headers}\r\n\r\n{{}}").as_bytes())
                    .is_err()
            );
        }
    }
}
