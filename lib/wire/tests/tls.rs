//! An engine behind TLS, on loopback: its certificate is checked before a
//! byte is sent, the client's is shown, the stream is read and written.

use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::Duration;

use fndn_tls::rustls::pki_types::{pem::PemObject, CertificateDer, PrivateKeyDer};
use fndn_tls::rustls::{server::WebPkiClientVerifier, ServerConnection, StreamOwned};
use fndn_tls::testkit::{CertKind, TestPki};
use vcft_wire::{Endpoint, Stream};

/// An engine that answers each line with `<line>!`; what each connection
/// brought is handed out when it ends (nothing where the handshake failed).
fn engine(pki: &TestPki, clients: bool) -> (u16, Receiver<String>) {
    let b = fndn_tls::server_builder();
    let b = if clients { b.with_client_cert_verifier(WebPkiClientVerifier::builder_with_provider(Arc::new(pki.root_store()), fndn_tls::provider()).build().unwrap()) } else { b.with_no_client_auth() };
    let chain = CertificateDer::pem_file_iter(&pki.cert_pem).unwrap().map(|c| c.unwrap()).collect();
    let cfg = Arc::new(b.with_single_cert(chain, PrivateKeyDer::from_pem_file(&pki.key_pem).unwrap()).unwrap());
    let l = std::net::TcpListener::bind("0.0.0.0:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        while let Ok((s, _)) = l.accept() {
            let mut r = BufReader::new(StreamOwned::new(ServerConnection::new(cfg.clone()).unwrap(), s));
            let mut all = String::new();
            loop {
                let mut line = String::new();
                if !r.read_line(&mut line).is_ok_and(|n| n > 0) {
                    break;
                }
                all.push_str(&line);
                if r.get_mut().write_all(format!("{}!\n", line.trim_end()).as_bytes()).and_then(|_| r.get_mut().flush()).is_err() {
                    break;
                }
            }
            if tx.send(all).is_err() {
                break;
            }
        }
    });
    (port, rx)
}

fn at(host: &str, port: u16, ca: Option<&Path>, pair: Option<(&PathBuf, Option<&PathBuf>)>, insecure: bool) -> Result<Stream, String> {
    let e = Endpoint::Tls { host: host.into(), port, ca: ca.map(Into::into), cert: pair.map(|p| p.0.clone()), key: pair.and_then(|p| p.1.cloned()), insecure };
    e.dial(Duration::from_secs(10))
}

/// One line there and back.
fn says(s: Stream) -> Result<String, String> {
    let (r, mut w, _end) = s.split();
    w.write_all(b"ping\n").and_then(|_| w.flush()).map_err(|e| e.to_string())?;
    let mut line = String::new();
    BufReader::new(r).read_line(&mut line).map_err(|e| e.to_string())?;
    Ok(line)
}

#[test]
fn an_engine_is_trusted_by_its_ca_and_its_name_before_a_byte_is_sent() {
    let (pki, other) = (TestPki::new(CertKind::EcdsaP256).unwrap(), TestPki::new(CertKind::EcdsaP256).unwrap());
    let (port, brought) = engine(&pki, false);
    for host in ["127.0.0.1", "localhost"] {
        assert_eq!(says(at(host, port, Some(&pki.ca_pem), None, false).unwrap()).unwrap(), "ping!\n", "{host}");
        assert_eq!(brought.recv().unwrap(), "ping\n");
    }
    for (host, ca) in [("127.0.0.1", Some(other.ca_pem.as_path())), ("127.0.0.1", None), ("127.0.0.2", Some(pki.ca_pem.as_path()))] {
        let e = at(host, port, ca, None, false).err().expect("refused");
        assert!(e.contains("certificate"), "{host}: {e}");
        assert_eq!(brought.recv().unwrap(), "", "{host}");
    }
    // unchecked where it is said so
    assert_eq!(says(at("127.0.0.2", port, None, None, true).unwrap()).unwrap(), "ping!\n");
}

#[test]
fn an_engine_that_asks_for_a_certificate_gets_it_with_its_key_only() {
    let pki = TestPki::new(CertKind::EcdsaP256).unwrap();
    let (port, brought) = engine(&pki, true);
    let to = |key: Option<&PathBuf>| at("127.0.0.1", port, Some(&pki.ca_pem), Some((&pki.cert_pem, key)), false).and_then(says);
    assert_eq!(to(Some(&pki.key_pem)).unwrap(), "ping!\n");
    assert_eq!(brought.recv().unwrap(), "ping\n");
    // the server says so once the handshake is done, or ends the stream
    assert_ne!(to(None).unwrap_or_default(), "ping!\n");
    assert_eq!(brought.recv().unwrap(), "");
}

#[test]
fn a_waiting_reader_ends_with_the_stream_and_a_terminal_waits_past_the_timeout() {
    let pki = TestPki::new(CertKind::EcdsaP256).unwrap();
    let (port, _brought) = engine(&pki, false);
    let e = Endpoint::Tls { host: "127.0.0.1".into(), port, ca: Some(pki.ca_pem.clone()), cert: None, key: None, insecure: false };
    // the engine serves one connection at a time: this one ends first
    {
        let (mut r, _w, _end) = e.dial(Duration::from_secs(1)).unwrap().split();
        assert!(r.read(&mut [0u8; 8]).is_err(), "a read is bounded");
    }
    let s = e.dial(Duration::from_secs(1)).unwrap();
    s.no_timeout();
    let (mut r, _w, mut end) = s.split();
    let (tx, rx) = channel();
    std::thread::spawn(move || tx.send(r.read(&mut [0u8; 8]).ok()));
    assert!(rx.recv_timeout(Duration::from_millis(1500)).is_err(), "still waiting");
    end.close();
    assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap().unwrap_or(0), 0);
}
