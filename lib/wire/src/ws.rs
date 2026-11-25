//! A websocket client (RFC 6455) over an upgraded [`http::Raw`] stream:
//! binary and text messages both ways, pings answered, the close said.
//! What Proxmox's terminal (termproxy) speaks.

use std::io::{Read, Write};

use crate::http::{self, Raw, Req};
use crate::Stream;

/// The key of a handshake: 16 bytes that need not be secret, base64.
fn key() -> String {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0) ^ ((std::process::id() as u128) << 64);
    base64(&t.to_le_bytes())
}

pub fn base64(b: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut o = String::new();
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        o.push(T[(n >> 18) as usize & 63] as char);
        o.push(T[(n >> 12) as usize & 63] as char);
        o.push(if c.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        o.push(if c.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    o
}

/// Open a websocket: `GET path` upgraded, with the caller's headers (the
/// authentication) and subprotocol.
pub fn connect(s: Stream, host: &str, path: &str, headers: &[(String, String)], subprotocol: Option<&str>) -> Result<Raw, String> {
    let mut req = Req::new("GET", path).header("Sec-WebSocket-Version", "13").header("Sec-WebSocket-Key", &key());
    if let Some(p) = subprotocol {
        req = req.header("Sec-WebSocket-Protocol", p);
    }
    for (k, v) in headers {
        req = req.header(k, v);
    }
    http::upgrade(s, host, &req, "websocket")
}

/// One frame as a client sends it (masked).
pub fn frame(opcode: u8, payload: &[u8], mask: [u8; 4]) -> Vec<u8> {
    let mut f = vec![0x80 | opcode];
    match payload.len() {
        n if n < 126 => f.push(0x80 | n as u8),
        n if n < 65536 => {
            f.push(0x80 | 126);
            f.extend_from_slice(&(n as u16).to_be_bytes());
        }
        n => {
            f.push(0x80 | 127);
            f.extend_from_slice(&(n as u64).to_be_bytes());
        }
    }
    f.extend_from_slice(&mask);
    f.extend(payload.iter().enumerate().map(|(i, b)| b ^ mask[i % 4]));
    f
}

fn mask() -> [u8; 4] {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(7);
    (t ^ 0x5bd1_e995).to_le_bytes()
}

/// Send a binary message.
pub fn send(w: &mut dyn Write, payload: &[u8]) -> std::io::Result<()> {
    w.write_all(&frame(2, payload, mask()))?;
    w.flush()
}

/// Send a frame of another kind (8 close, 9 ping, 10 pong, 1 text).
pub fn send_op(w: &mut dyn Write, opcode: u8, payload: &[u8]) -> std::io::Result<()> {
    w.write_all(&frame(opcode, payload, mask()))?;
    w.flush()
}

/// What the other side sent.
#[derive(Debug, PartialEq, Eq)]
pub enum Msg {
    Data(Vec<u8>),
    Ping(Vec<u8>),
    Close,
}

/// Read the next frame (a continuation is data like its first frame;
/// pongs are passed over). `Ok(None)` = the stream ended.
pub fn recv(r: &mut dyn Read) -> std::io::Result<Option<Msg>> {
    loop {
        let mut h = [0u8; 2];
        match r.read_exact(&mut h) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
            Err(e) => return Err(e),
        }
        let opcode = h[0] & 0x0f;
        let masked = h[1] & 0x80 != 0;
        let mut len = (h[1] & 0x7f) as u64;
        if len == 126 {
            let mut b = [0u8; 2];
            r.read_exact(&mut b)?;
            len = u16::from_be_bytes(b) as u64;
        } else if len == 127 {
            let mut b = [0u8; 8];
            r.read_exact(&mut b)?;
            len = u64::from_be_bytes(b);
        }
        if len > 16 << 20 {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "a websocket frame over 16 MiB"));
        }
        let mut m = [0u8; 4];
        if masked {
            r.read_exact(&mut m)?;
        }
        let mut p = vec![0u8; len as usize];
        r.read_exact(&mut p)?;
        if masked {
            p.iter_mut().enumerate().for_each(|(i, b)| *b ^= m[i % 4]);
        }
        match opcode {
            0..=2 => return Ok(Some(Msg::Data(p))),
            8 => return Ok(Some(Msg::Close)),
            9 => return Ok(Some(Msg::Ping(p))),
            _ => continue,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_is_masked_and_read_back() {
        assert_eq!(base64(b"Man"), "TWFu");
        assert_eq!(base64(b"Ma"), "TWE=");
        assert_eq!(base64(b"M"), "TQ==");
        let f = frame(2, b"ls\n", [1, 2, 3, 4]);
        assert_eq!(&f[..2], &[0x82, 0x83]);
        assert_eq!(recv(&mut &f[..]).unwrap(), Some(Msg::Data(b"ls\n".to_vec())));
        let big = vec![7u8; 300];
        let f = frame(2, &big, [9, 9, 9, 9]);
        assert_eq!((f[1], &f[2..4]), (0x80 | 126, &[1u8, 44][..]));
        assert_eq!(recv(&mut &f[..]).unwrap(), Some(Msg::Data(big)));
        // the server's frames are not masked: pong passed over, then data, then close
        let srv = [&[0x8a, 0][..], &[0x81, 2, b'O', b'K'], &[0x89, 1, b'p'], &[0x88, 0]].concat();
        let mut r = &srv[..];
        assert_eq!(recv(&mut r).unwrap(), Some(Msg::Data(b"OK".to_vec())));
        assert_eq!(recv(&mut r).unwrap(), Some(Msg::Ping(b"p".to_vec())));
        assert_eq!(recv(&mut r).unwrap(), Some(Msg::Close));
        assert_eq!(recv(&mut r).unwrap(), None);
    }
}
