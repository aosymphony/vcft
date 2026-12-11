//! A SIGNATURE OF AN IMAGE: somebody who holds a key says "this digest". Two
//! forms are read, both cosign's: the attachment (a small document naming the
//! digest, and the key's signature over its bytes) and the sigstore bundle
//! (an in-toto statement in a DSSE envelope). The image is the digest, so a
//! signature that names another digest is none of this image's, whoever made
//! it.
//!
//! An image of several platforms is signed as a whole: its index. An image
//! pushed from here has another digest in the registry than here (it was
//! packed again), but the same configuration, which is its id. The registry's
//! documents that lead from the signed digest to the image are then part of
//! the evidence.

use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{self as s, EcdsaKeyPair, UnparsedPublicKey};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::sha256;

/// cosign's own words of an image's signature in an in-toto statement.
const SIGN_PREDICATE: &str = "https://sigstore.dev/cosign/sign/";
/// what a cosign attachment says it is
const ATTACHED: &str = "cosign container image signature";

/// One signature as the registry holds it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Signature {
    /// empty = an attachment's payload, signed as it is; else the DSSE
    /// envelope's payload type
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub dsse: String,
    /// base64
    pub payload: String,
    /// base64
    pub signature: String,
}

/// What was found about an image: kept, it can be checked again without the
/// registry — the check itself is never kept.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Evidence {
    pub signatures: Vec<Signature>,
    /// the registry's manifests that lead from the image to what was signed,
    /// the image's own first
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub documents: Vec<String>,
}

/// A public key: its PEM, or why it is none.
pub fn public_key(pem: &str) -> Result<Vec<u8>, String> {
    let der = pem_block(pem, "PUBLIC KEY")?;
    // an algorithm no check here knows is refused when the key is given, not
    // when an image shall start
    let known = [&b"\x06\x07\x2a\x86\x48\xce\x3d\x02\x01"[..], b"\x06\x09\x2a\x86\x48\x86\xf7\x0d\x01\x01\x01", b"\x06\x03\x2b\x65\x70"];
    if known.iter().any(|oid| der.windows(oid.len()).take(20).any(|w| w == *oid)) {
        Ok(der)
    } else {
        Err("a key of ECDSA (P-256, P-384), RSA or Ed25519 is needed".into())
    }
}

fn pem_block(pem: &str, kind: &str) -> Result<Vec<u8>, String> {
    let (begin, end) = (format!("-----BEGIN {kind}-----"), format!("-----END {kind}-----"));
    let b = pem.find(&begin).map(|i| i + begin.len()).ok_or_else(|| format!("no PEM text with \"BEGIN {kind}\""))?;
    let e = pem[b..].find(&end).ok_or_else(|| format!("the PEM text has no \"END {kind}\""))?;
    B64.decode(pem[b..b + e].split_whitespace().collect::<String>()).map_err(|e| format!("the PEM text is no base64: {e}"))
}

/// A key's short name: the SHA-256 of its DER form, the first 16 digits.
pub fn fingerprint(pem: &str) -> String {
    public_key(pem).map(|d| sha256(&d)[7..23].to_string()).unwrap_or_default()
}

/// The 32 raw bytes of an Ed25519 key, the DER form of the others.
fn verified(der: &[u8], message: &[u8], sig: &[u8]) -> bool {
    let algs: [&'static dyn s::VerificationAlgorithm; 4] = [&s::ECDSA_P256_SHA256_ASN1, &s::ECDSA_P384_SHA384_ASN1, &s::RSA_PKCS1_2048_8192_SHA256, &s::RSA_PSS_2048_8192_SHA256];
    algs.iter().any(|a| UnparsedPublicKey::new(*a, der).verify(message, sig).is_ok())
        || (der.len() == 44 && UnparsedPublicKey::new(&s::ED25519, &der[12..]).verify(message, sig).is_ok())
}

/// DSSE's pre-authentication encoding: what a bundle's signature is over.
fn pae(kind: &str, payload: &[u8]) -> Vec<u8> {
    let mut m = format!("DSSEv1 {} {kind} {} ", kind.len(), payload.len()).into_bytes();
    m.extend_from_slice(payload);
    m
}

/// The digests a signed document is about.
fn says(sig: &Signature, payload: &[u8]) -> Vec<String> {
    let Ok(v) = serde_json::from_slice::<Value>(payload) else { return Vec::new() };
    if sig.dsse.is_empty() {
        if v.pointer("/critical/type").and_then(Value::as_str) != Some(ATTACHED) {
            return Vec::new();
        }
        return v.pointer("/critical/image/docker-manifest-digest").and_then(Value::as_str).map(str::to_string).into_iter().collect();
    }
    // a signed bill of materials or a provenance is no signature of the image
    if !v["predicateType"].as_str().unwrap_or("").starts_with(SIGN_PREDICATE) {
        return Vec::new();
    }
    v["subject"].as_array().into_iter().flatten().filter_map(|x| x.pointer("/digest/sha256").and_then(Value::as_str)).map(|h| format!("sha256:{h}")).collect()
}

/// Is a manifest (its bytes) of this image: an index that lists one of its
/// digests, or the manifest of its configuration?
pub fn is_of(manifest: &str, image: &[String]) -> bool {
    let has = |v: &Value| v.as_str().is_some_and(|d| image.iter().any(|i| i == d));
    serde_json::from_str::<Value>(manifest).is_ok_and(|v| has(&v["config"]["digest"]) || v["manifests"].as_array().into_iter().flatten().any(|m| has(&m["digest"])))
}

/// WHICH KEY SIGNED THE IMAGE: the number of the first of `keys` (PEM) that a
/// signature of one of the image's `digests` (its id among them) was made with, or why there is
/// none.
pub fn check(e: &Evidence, digests: &[String], keys: &[String]) -> Result<usize, String> {
    if keys.is_empty() {
        return Err("the rule names no key".into());
    }
    let mut image: Vec<String> = digests.to_vec();
    for d in &e.documents {
        if is_of(d, &image) {
            image.push(sha256(d.as_bytes()));
        }
    }
    if e.signatures.is_empty() {
        return Err("it is not signed".into());
    }
    let mut other = 0;
    for sig in &e.signatures {
        let (Ok(payload), Ok(bytes)) = (B64.decode(&sig.payload), B64.decode(&sig.signature)) else { continue };
        if !says(sig, &payload).iter().any(|d| image.contains(d)) {
            other += 1;
            continue;
        }
        let message = if sig.dsse.is_empty() { payload } else { pae(&sig.dsse, &payload) };
        for (i, k) in keys.iter().enumerate() {
            if public_key(k).is_ok_and(|der| verified(&der, &message, &bytes)) {
                return Ok(i);
            }
        }
    }
    Err(if other == e.signatures.len() { "its signatures are of another image".into() } else { "none of its signatures was made with a key of the rule".into() })
}

/// Sign a digest: the document that names it and the signature over it, with
/// a private key in PEM (PKCS #8, ECDSA P-256).
pub fn sign(repository: &str, digest: &str, key_pem: &str) -> Result<Signature, String> {
    if key_pem.contains("ENCRYPTED") {
        return Err("the key is encrypted: keep it as a secret (safe://…) and give it unencrypted from there".into());
    }
    if key_pem.contains("BEGIN EC PRIVATE KEY") {
        return Err("the key is in the old EC form: openssl pkcs8 -topk8 -nocrypt makes the PKCS #8 form of it".into());
    }
    let der = pem_block(key_pem, "PRIVATE KEY")?;
    let pair = EcdsaKeyPair::from_pkcs8(&s::ECDSA_P256_SHA256_ASN1_SIGNING, &der).map_err(|_| "a private key of ECDSA P-256 is needed".to_string())?;
    let payload = serde_json::json!({
        "critical": { "identity": { "docker-reference": repository }, "image": { "docker-manifest-digest": digest }, "type": ATTACHED },
        "optional": Value::Null,
    })
    .to_string();
    let sig = pair.sign(&SystemRandom::new(), payload.as_bytes()).map_err(|_| "the key does not sign".to_string())?;
    Ok(Signature { dsse: String::new(), payload: B64.encode(payload), signature: B64.encode(sig.as_ref()) })
}

/// A signature in a sigstore bundle (what cosign 3 writes), `None` for
/// anything else.
pub fn of_bundle(text: &str) -> Vec<Signature> {
    let Ok(v) = serde_json::from_str::<Value>(text) else { return Vec::new() };
    let e = &v["dsseEnvelope"];
    let (Some(kind), Some(payload)) = (e["payloadType"].as_str(), e["payload"].as_str()) else { return Vec::new() };
    e["signatures"].as_array().into_iter().flatten().filter_map(|x| x["sig"].as_str()).map(|sig| Signature { dsse: kind.into(), payload: payload.into(), signature: sig.into() }).collect()
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use aws_lc_rs::signature::KeyPair;

    /// A P-256 key pair, both in PEM.
    pub fn pair() -> (String, String) {
        let doc = EcdsaKeyPair::generate_pkcs8(&s::ECDSA_P256_SHA256_ASN1_SIGNING, &SystemRandom::new()).unwrap();
        let p = EcdsaKeyPair::from_pkcs8(&s::ECDSA_P256_SHA256_ASN1_SIGNING, doc.as_ref()).unwrap();
        let mut spki = b"\x30\x59\x30\x13\x06\x07\x2a\x86\x48\xce\x3d\x02\x01\x06\x08\x2a\x86\x48\xce\x3d\x03\x01\x07\x03\x42\x00".to_vec();
        spki.extend_from_slice(p.public_key().as_ref());
        let pem = |k: &str, b: &[u8]| format!("-----BEGIN {k}-----\n{}\n-----END {k}-----\n", B64.encode(b));
        (pem("PRIVATE KEY", doc.as_ref()), pem("PUBLIC KEY", &spki))
    }

    const D: &str = "sha256:2ad0f98cb13160c4773c945ef93f88b25831c7f27cd3780d72a7e78b210ea72b";

    // tests: sign image, verify image
    #[test]
    fn a_signature_is_of_one_digest_by_one_key() {
        let ((priv1, pub1), (_, pub2)) = (pair(), pair());
        let e = Evidence { signatures: vec![sign("quay.io/team/web", D, &priv1).unwrap()], ..Evidence::default() };
        let d = vec![D.to_string()];
        assert_eq!(check(&e, &d, &[pub2.clone(), pub1.clone()]), Ok(1));
        assert!(check(&e, &d, std::slice::from_ref(&pub2)).unwrap_err().contains("none of its signatures"));
        assert!(check(&e, &["sha256:aa".into()], std::slice::from_ref(&pub1)).unwrap_err().contains("another image"));
        assert!(check(&Evidence::default(), &d, std::slice::from_ref(&pub1)).unwrap_err().contains("not signed"));
        // a payload changed after it was signed
        let mut bad = e.clone();
        bad.signatures[0].payload = B64.encode(String::from_utf8(B64.decode(&bad.signatures[0].payload).unwrap()).unwrap().replace("2ad0", "3ad0"));
        assert!(check(&bad, &[D.replace("2ad0", "3ad0")], &[pub1]).is_err());
    }

    // tests: verify image
    #[test]
    fn a_signed_index_is_of_the_platforms_it_lists() {
        let (key, public) = pair();
        let index = format!("{{\"manifests\":[{{\"digest\":\"{D}\"}}]}}");
        let e = Evidence { signatures: vec![sign("r", &sha256(index.as_bytes()), &key).unwrap()], documents: vec![index] };
        assert_eq!(check(&e, &[D.into()], std::slice::from_ref(&public)), Ok(0));
        assert!(check(&e, &["sha256:bb".into()], &[public]).is_err(), "a platform the index does not list");
    }

    // tests: verify image
    #[test]
    fn a_bundle_signs_the_image_and_a_signed_bill_of_materials_does_not() {
        let (key, public) = pair();
        let p = EcdsaKeyPair::from_pkcs8(&s::ECDSA_P256_SHA256_ASN1_SIGNING, &pem_block(&key, "PRIVATE KEY").unwrap()).unwrap();
        let bundle = |predicate: &str| {
            let st = serde_json::json!({ "_type": "https://in-toto.io/Statement/v1", "predicateType": predicate, "subject": [{ "digest": { "sha256": &D[7..] } }] }).to_string();
            let kind = "application/vnd.in-toto+json";
            let sig = p.sign(&SystemRandom::new(), &pae(kind, st.as_bytes())).unwrap();
            let text = serde_json::json!({ "dsseEnvelope": { "payloadType": kind, "payload": B64.encode(&st), "signatures": [{ "sig": B64.encode(sig.as_ref()) }] } }).to_string();
            Evidence { signatures: of_bundle(&text), ..Evidence::default() }
        };
        assert_eq!(check(&bundle("https://sigstore.dev/cosign/sign/v1"), &[D.into()], std::slice::from_ref(&public)), Ok(0));
        assert!(check(&bundle("https://spdx.dev/Document"), &[D.into()], &[public]).is_err());
        assert!(of_bundle("{}").is_empty() && of_bundle("x").is_empty());
    }

    // tests: create image-rule, sign image
    #[test]
    fn keys_are_read_or_refused_with_the_reason() {
        let (key, public) = pair();
        assert!(public_key(&public).is_ok() && fingerprint(&public).len() == 16);
        assert!(public_key(&key).is_err(), "a private key is no public one");
        assert!(sign("r", D, &public).is_err());
        assert!(sign("r", D, "-----BEGIN EC PRIVATE KEY-----").unwrap_err().contains("pkcs8"));
        assert!(sign("r", D, "-----BEGIN ENCRYPTED SIGSTORE PRIVATE KEY-----").unwrap_err().contains("encrypted"));
    }
}
