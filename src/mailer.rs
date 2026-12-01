//! Send mail through the local Proton Mail Bridge (STARTTLS, self-signed cert on loopback).

use crate::config::EmailConfig;
use anyhow::{Result, bail};
use lettre::message::{Mailbox, MultiPart};
use lettre::transport::smtp::authentication::Credentials;
use lettre::transport::smtp::client::{Tls, TlsParameters};
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};

fn is_loopback(host: &str) -> bool {
    host == "localhost" || host.parse::<std::net::IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

pub fn configured(cfg: &EmailConfig) -> bool {
    !cfg.username.is_empty() && !cfg.password.is_empty()
}

pub async fn send(cfg: &EmailConfig, subject: &str, html: String, text: String) -> Result<()> {
    if !configured(cfg) {
        bail!("email not configured");
    }
    let from: Mailbox = format!("{} <{}>", cfg.from_name, cfg.username).parse()?;
    let to: Mailbox = (if cfg.to.is_empty() { &cfg.username } else { &cfg.to }).parse()?;
    let msg = Message::builder()
        .from(from)
        .to(to)
        .subject(subject)
        .multipart(MultiPart::alternative_plain_html(text, html))?;

    let mut tls = TlsParameters::builder(cfg.smtp_host.clone());
    if is_loopback(&cfg.smtp_host) {
        // Proton Bridge uses a self-signed certificate on 127.0.0.1; traffic never leaves the machine.
        tls = tls.dangerous_accept_invalid_certs(true).dangerous_accept_invalid_hostnames(true);
    }
    let transport = AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(&cfg.smtp_host)
        .port(cfg.smtp_port)
        .tls(Tls::Required(tls.build()?))
        .credentials(Credentials::new(cfg.username.clone(), cfg.password.clone()))
        .build();
    transport.send(msg).await?;
    Ok(())
}
