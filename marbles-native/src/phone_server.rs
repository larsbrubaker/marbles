//! Tiny HTTP server that serves the embedded phone controller page over
//! the LAN. The QR encodes this server's URL so a phone on the same Wi-Fi
//! can scan it, load the page, and start streaming tilt data over WebRTC.
//!
//! Hand-rolled rather than pulling in axum + tower-http — the surface is
//! one static file at one route, so the dep cost isn't worth it.

use std::net::IpAddr;

use tokio::io::{AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::io::AsyncBufReadExt;
use tokio::net::{TcpListener, TcpStream};

const PHONE_HTML: &str = include_str!("../phone.html");

/// What the QR should encode. Includes the LAN-reachable host + port plus
/// the static path `/phone.html`.
pub struct PhoneServer {
    pub url: String,
}

/// Bind to `0.0.0.0:0` (kernel-chosen port), spawn an accept loop, and
/// return the LAN-reachable URL. The returned future resolves as soon as
/// the listener is bound — incoming requests are handled by background
/// tokio tasks that outlive this call.
pub async fn start() -> Result<PhoneServer, String> {
    let listener = TcpListener::bind("0.0.0.0:0")
        .await
        .map_err(|e| format!("bind: {e}"))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("local_addr: {e}"))?
        .port();
    let host = local_ip_address::local_ip()
        .map(|ip: IpAddr| ip.to_string())
        .unwrap_or_else(|_| "127.0.0.1".to_string());
    let url = format!("http://{host}:{port}/phone.html");

    tokio::spawn(async move {
        loop {
            match listener.accept().await {
                Ok((sock, _peer)) => {
                    tokio::spawn(async move {
                        if let Err(err) = handle(sock).await {
                            eprintln!("marbles phone-server: {err}");
                        }
                    });
                }
                Err(err) => {
                    eprintln!("marbles phone-server accept: {err}");
                    // Brief pause prevents hot-spin if listening fails
                    // repeatedly (e.g. permission was revoked).
                    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                }
            }
        }
    });

    Ok(PhoneServer { url })
}

async fn handle(mut sock: TcpStream) -> std::io::Result<()> {
    // Consume just the request line — we serve the same response on any
    // path except `/favicon.ico` (which we 404 to keep browsers quiet).
    let (read_half, write_half) = sock.split();
    let mut reader = BufReader::new(read_half);
    let mut request_line = String::new();
    reader.read_line(&mut request_line).await?;
    // Drain headers without parsing.
    let mut header_buf = [0u8; 2048];
    let _ = tokio::time::timeout(
        std::time::Duration::from_millis(20),
        reader.read(&mut header_buf),
    )
    .await;

    let mut writer = write_half;
    let want_favicon = request_line.split_whitespace().nth(1) == Some("/favicon.ico");
    if want_favicon {
        let body = b"";
        let response = format!(
            "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        );
        writer.write_all(response.as_bytes()).await?;
        let _ = writer.write_all(body).await;
    } else {
        let body = PHONE_HTML.as_bytes();
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: text/html; charset=utf-8\r\nCache-Control: no-cache\r\nConnection: close\r\n\r\n",
            body.len()
        );
        writer.write_all(response.as_bytes()).await?;
        writer.write_all(body).await?;
    }
    writer.shutdown().await?;
    Ok(())
}
