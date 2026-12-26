//! Single-request, bounded HTTP/1.1 client for a signed HTTP(S) mirror. Supply a new
//! connected socket for each poll or install. No redirects, credentials or chunking.
use crate::{Error, Hash, MAX_INDEX, Remote, Result, Verified, Watch};
use alloc::{format, string::String, vec};
use core::net::SocketAddrV4;
use embedded_io_async::{Read, Write};

/// The normalized directory containing index.json and its object tree.
#[derive(Debug)]
pub struct Endpoint<'a> {
    pub base: &'a str,
    pub host: &'a str,
    pub port: u16,
    pub tls: bool,
    authority: &'a str,
    prefix: &'a str,
}
impl<'a> Endpoint<'a> {
    pub fn parse(input: &'a str) -> Result<Self> {
        let base = input.trim().trim_end_matches('/');
        let base = base.strip_suffix("/index.json").unwrap_or(base);
        if base.len() > 1500
            || !base.bytes().all(|b| b.is_ascii_graphic())
            || base.contains(['@', '?', '#', '\\'])
        {
            return Err(Error::Invalid);
        }
        let (scheme, rest) = base.split_once("://").ok_or(Error::Invalid)?;
        let tls = match scheme {
            "https" => true,
            "http" => false,
            _ => return Err(Error::Unsupported),
        };
        let split = rest.find('/').unwrap_or(rest.len());
        let (authority, prefix) = rest.split_at(split);
        let (host, port) = match authority.split_once(':') {
            Some((host, p)) if p.bytes().all(|b| b.is_ascii_digit()) => {
                (host, p.parse::<u16>().map_err(|_| Error::Invalid)?)
            }
            Some(_) => return Err(Error::Invalid),
            None => (authority, if tls { 443 } else { 80 }),
        };
        if port == 0
            || host.len() > 253
            || host.split('.').any(|s| {
                s.is_empty()
                    || s.len() > 63
                    || s.starts_with('-')
                    || s.ends_with('-')
                    || !s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            })
            || prefix.split('/').any(|s| matches!(s, "." | ".."))
        {
            return Err(Error::Invalid);
        }
        if !tls
            && !host
                .parse::<core::net::Ipv4Addr>()
                .is_ok_and(|a| a.is_private() || a.is_loopback())
        {
            return Err(Error::Unsupported);
        }
        Ok(Self {
            base,
            host,
            port,
            tls,
            authority,
            prefix,
        })
    }
}

pub struct Lan<S> {
    socket: S,
    authority: String,
    prefix: String,
    buffer: [u8; 3072],
    start: usize,
    end: usize,
    remaining: u64,
}
impl<S: Read + Write> Lan<S> {
    pub fn new(socket: S, address: SocketAddrV4) -> Result<Self> {
        if !address.ip().is_private() || address.port() == 0 {
            return Err(Error::Unsupported);
        }
        Ok(Self {
            socket,
            authority: format!("{address}"),
            prefix: String::new(),
            buffer: [0; 3072],
            start: 0,
            end: 0,
            remaining: 0,
        })
    }
    /// `socket` must already have verified the TLS peer for HTTPS endpoints.
    pub fn connected(socket: S, endpoint: &Endpoint<'_>) -> Self {
        Self {
            socket,
            authority: endpoint.authority.into(),
            prefix: endpoint.prefix.into(),
            buffer: [0; 3072],
            start: 0,
            end: 0,
            remaining: 0,
        }
    }
    async fn get(
        &mut self,
        path: &str,
        etag: Option<&str>,
        offset: u64,
        total: Option<u64>,
    ) -> Result<(u16, Option<String>)> {
        if self.end != 0
            || path.len() > 160
            || !path
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-./".contains(&b))
            || path.contains("..")
        {
            return Err(Error::Invalid);
        }
        let condition = if let Some(tag) = etag {
            if tag.len() > 128 || !tag.bytes().all(|b| b.is_ascii_graphic()) {
                return Err(Error::Invalid);
            }
            format!("If-None-Match: {tag}\r\n")
        } else if offset > 0 {
            format!("Range: bytes={offset}-\r\n")
        } else {
            String::new()
        };
        let request = format!(
            "GET {}/{path} HTTP/1.1\r\nHost: {}\r\n{condition}Accept-Encoding: identity\r\nConnection: close\r\n\r\n",
            self.prefix, self.authority
        );
        self.socket
            .write_all(request.as_bytes())
            .await
            .map_err(|_| Error::Io)?;
        self.socket.flush().await.map_err(|_| Error::Io)?;
        let head = &mut self.buffer;
        self.start = loop {
            if self.end == head.len() {
                return Err(Error::TooLarge);
            }
            let n = self
                .socket
                .read(&mut head[self.end..])
                .await
                .map_err(|_| Error::Io)?;
            if n == 0 {
                return Err(Error::Interrupted);
            }
            self.end += n;
            if let Some(i) = head[..self.end].windows(4).position(|s| s == b"\r\n\r\n") {
                break i + 4;
            }
        };
        let mut headers = [httparse::EMPTY_HEADER; 24];
        let mut response = httparse::Response::new(&mut headers);
        if !response
            .parse(&head[..self.start])
            .map_err(|_| Error::Invalid)?
            .is_complete()
        {
            return Err(Error::Invalid);
        }
        let code = response.code.ok_or(Error::Invalid)?;
        if code == 304 && etag.is_some() {
            return Ok((304, None));
        }
        if code != if offset == 0 { 200 } else { 206 } {
            return Err(Error::Invalid);
        }
        let mut length = None;
        let mut range = None;
        let mut tag = None;
        for h in response.headers.iter() {
            if h.name.eq_ignore_ascii_case("transfer-encoding")
                || h.name.eq_ignore_ascii_case("content-encoding")
            {
                return Err(Error::Unsupported);
            }
            if h.name.eq_ignore_ascii_case("content-length") {
                if length.is_some() {
                    return Err(Error::Invalid);
                }
                length = Some(
                    core::str::from_utf8(h.value)
                        .map_err(|_| Error::Invalid)?
                        .parse::<u64>()
                        .map_err(|_| Error::Invalid)?,
                );
            }
            if h.name.eq_ignore_ascii_case("content-range") && range.replace(h.value).is_some() {
                return Err(Error::Invalid);
            }
            if h.name.eq_ignore_ascii_case("etag")
                && h.value.len() <= 128
                && h.value.iter().all(u8::is_ascii_graphic)
            {
                tag = Some(String::from(
                    core::str::from_utf8(h.value).map_err(|_| Error::Invalid)?,
                ));
            }
        }
        let size = length.ok_or(Error::Invalid)?;
        if size < (self.end - self.start) as u64
            || total.is_some_and(|n| n.checked_sub(offset) != Some(size))
        {
            return Err(Error::Invalid);
        }
        if offset > 0 {
            let n = total.ok_or(Error::Invalid)?;
            if range != Some(format!("bytes {offset}-{}/{n}", n - 1).as_bytes()) {
                return Err(Error::Invalid);
            }
        } else if range.is_some() {
            return Err(Error::Invalid);
        }
        self.remaining = size;
        Ok((code, tag))
    }
    pub async fn poll(self, pin: &Hash, state: &mut Watch, max: usize) -> Result<Verified> {
        self.observe(Some(&crate::hex(pin)), state, max).await
    }
    pub async fn observe(
        mut self,
        publisher: Option<&str>,
        state: &mut Watch,
        max: usize,
    ) -> Result<Verified> {
        let (code, tag) = self
            .get("index.json", state.etag.as_deref(), 0, None)
            .await?;
        if code == 304 {
            return state.observe(publisher, None);
        }
        if self.remaining > max.min(MAX_INDEX) as u64 {
            return Err(Error::TooLarge);
        }
        let mut data = vec![0; self.remaining as usize];
        let mut cursor = 0;
        while cursor < data.len() {
            cursor += Remote::read(&mut self, &mut data[cursor..]).await?;
        }
        state.observe(publisher, Some((tag, data)))
    }
}
impl<S: Read + Write> Remote for Lan<S> {
    async fn open(&mut self, path: &str, offset: u64, size: u64) -> Result<()> {
        if offset >= size {
            return Err(Error::Invalid);
        }
        self.get(path, None, offset, Some(size)).await?;
        Ok(())
    }
    async fn read(&mut self, dst: &mut [u8]) -> Result<usize> {
        let cap = self.remaining.min(dst.len() as u64) as usize;
        if cap == 0 {
            return Ok(0);
        }
        let n = if self.start < self.end {
            let n = cap.min(self.end - self.start);
            dst[..n].copy_from_slice(&self.buffer[self.start..self.start + n]);
            self.start += n;
            n
        } else {
            self.socket
                .read(&mut dst[..cap])
                .await
                .map_err(|_| Error::Io)?
        };
        if n == 0 {
            return Err(Error::Interrupted);
        }
        self.remaining -= n as u64;
        Ok(n)
    }
}
