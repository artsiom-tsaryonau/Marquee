//! Calls to another of the owner's computers: encrypted, and only to the one whose
//! certificate was seen while pairing.
use crate::error::{AppError, Result};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::io::Read;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio_rustls::rustls::client::danger::{
    HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier,
};
use tokio_rustls::rustls::{self, pki_types, DigitallySignedStruct, SignatureScheme};

const MAX_ANSWER: u64 = 64 * 1024 * 1024;
const MAX_COVER: u64 = 8 * 1024 * 1024;

/// Accepts one certificate, by its SHA-256. Before pairing there is none to compare
/// with: it takes what it gets and remembers it, for the owner to compare.
#[derive(Debug)]
struct Pinned {
    expected: Option<String>,
    seen: Mutex<Option<String>>,
}

impl ServerCertVerifier for Pinned {
    fn verify_server_cert(
        &self,
        certificate: &pki_types::CertificateDer<'_>,
        _: &[pki_types::CertificateDer<'_>],
        _: &pki_types::ServerName<'_>,
        _: &[u8],
        _: pki_types::UnixTime,
    ) -> std::result::Result<ServerCertVerified, rustls::Error> {
        let fingerprint = format!("{:x}", Sha256::digest(certificate));
        let right = self.expected.as_ref().is_none_or(|e| *e == fingerprint);
        *self.seen.lock().unwrap_or_else(|e| e.into_inner()) = Some(fingerprint);
        match right {
            true => Ok(ServerCertVerified::assertion()),
            false => Err(rustls::Error::General("another computer".into())),
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        certificate: &pki_types::CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, rustls::Error> {
        let provider = rustls::crypto::ring::default_provider();
        rustls::crypto::verify_tls12_signature(
            message,
            certificate,
            signature,
            &provider.signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        certificate: &pki_types::CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, rustls::Error> {
        let provider = rustls::crypto::ring::default_provider();
        rustls::crypto::verify_tls13_signature(
            message,
            certificate,
            signature,
            &provider.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        rustls::crypto::ring::default_provider()
            .signature_verification_algorithms
            .supported_schemes()
    }
}

pub(super) struct Client {
    agent: ureq::Agent,
    address: SocketAddr,
    token: String,
    certificate: Arc<Pinned>,
}

fn unreachable() -> AppError {
    AppError::new("COMPUTER_OFFLINE", "That computer does not answer")
}

impl Client {
    /// `fingerprint` is `None` only to look at a computer before pairing with it.
    pub fn new(address: SocketAddr, fingerprint: Option<&str>, token: &str) -> Result<Self> {
        if !marquee_torrent::is_local_ip(address.ip()) || address.port() == 0 {
            return Err(super::err(
                "Only a computer in your home network can be used",
            ));
        }
        let certificate = Arc::new(Pinned {
            expected: fingerprint.map(str::to_string),
            seen: Mutex::default(),
        });
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let tls = rustls::ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(|e| super::err(e.to_string()))?
            .dangerous()
            .with_custom_certificate_verifier(Arc::clone(&certificate) as Arc<_>)
            .with_no_client_auth();
        let agent = ureq::AgentBuilder::new()
            .tls_config(Arc::new(tls))
            .timeout_connect(Duration::from_secs(3))
            .timeout(Duration::from_secs(30))
            // An answer never leads to another address.
            .redirects(0)
            .build();
        Ok(Self {
            agent,
            address,
            token: token.to_string(),
            certificate,
        })
    }

    /// The certificate of the computer that answered.
    pub fn fingerprint(&self) -> Option<String> {
        let seen = &self.certificate.seen;
        seen.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn call(&self, method: &str, path: &str, body: Option<&Value>) -> Result<ureq::Response> {
        let mut request = self
            .agent
            .request(method, &format!("https://{}{path}", self.address));
        if !self.token.is_empty() {
            request = request.set("Authorization", &format!("Bearer {}", self.token));
        }
        let answer = match body {
            Some(body) => request.send_string(&body.to_string()),
            None => request.call(),
        };
        match answer {
            Ok(answer) if answer.status() == 200 => Ok(answer),
            Ok(_) => Err(super::err("That computer gave an unexpected answer")),
            Err(ureq::Error::Status(401, _)) => Err(AppError::new(
                "UNAUTHORIZED",
                "That computer no longer knows this one",
            )),
            Err(ureq::Error::Status(_, answer)) => {
                let mut text = String::new();
                let _ = answer.into_reader().take(4096).read_to_string(&mut text);
                let said = serde_json::from_str::<Value>(&text).ok();
                let said = said.as_ref().and_then(|v| v["message"].as_str());
                Err(super::err(
                    said.unwrap_or("That computer refused")
                        .chars()
                        .take(300)
                        .collect::<String>(),
                ))
            }
            Err(ureq::Error::Transport(_)) => Err(unreachable()),
        }
    }

    fn json(answer: ureq::Response) -> Result<Value> {
        let mut bytes = Vec::new();
        answer
            .into_reader()
            .take(MAX_ANSWER)
            .read_to_end(&mut bytes)
            .map_err(|_| unreachable())?;
        serde_json::from_slice(&bytes)
            .map_err(|_| super::err("That computer gave an unexpected answer"))
    }

    pub fn get(&self, path: &str) -> Result<Value> {
        Self::json(self.call("GET", path, None)?)
    }

    pub fn post(&self, path: &str, body: &Value) -> Result<Value> {
        Self::json(self.call("POST", path, Some(body))?)
    }

    pub fn cover(&self, game: &str) -> Result<Vec<u8>> {
        let mut bytes = Vec::new();
        self.call("GET", &format!("/cover/{game}"), None)?
            .into_reader()
            .take(MAX_COVER)
            .read_to_end(&mut bytes)
            .map_err(|_| unreachable())?;
        Ok(bytes)
    }
}
