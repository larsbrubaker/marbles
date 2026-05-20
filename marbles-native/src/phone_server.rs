//! Tiny HTTP server that serves the mobile Marbles bootstrap over the LAN.
//! The QR encodes this server's URL so a phone on the same Wi-Fi can scan it
//! and run the same Rust/agg-gui WASM application as desktop.
//!
//! Owns: static HTTP delivery for the bootstrap page and wasm-pack artifacts.
//! It must not render phone UI or implement game behavior; those live in
//! `marbles-core`.

use std::net::IpAddr;
use std::path::PathBuf;

use tokio::io::AsyncBufReadExt;
use tokio::io::{AsyncReadExt, AsyncWriteExt, BufReader};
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
    // Consume just the request line; the server only exposes the bootstrap
    // page plus generated wasm-pack files under `/pkg/`.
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
    let path = request_line.split_whitespace().nth(1).unwrap_or("/");
    if path == "/favicon.ico" {
        let response = "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
        writer.write_all(response.as_bytes()).await?;
    } else if let Some(pkg_file) = path.strip_prefix("/pkg/") {
        if let Some((body, content_type)) = read_pkg_asset(pkg_file).await {
            write_response(&mut writer, &body, content_type).await?;
        } else {
            let response =
                "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
            writer.write_all(response.as_bytes()).await?;
        }
    } else {
        write_response(
            &mut writer,
            PHONE_HTML.as_bytes(),
            "text/html; charset=utf-8",
        )
        .await?;
    }
    writer.shutdown().await?;
    Ok(())
}

async fn read_pkg_asset(pkg_file: &str) -> Option<(Vec<u8>, &'static str)> {
    if pkg_file.contains('/') || pkg_file.contains('\\') || pkg_file.starts_with('.') {
        return None;
    }

    let path = wasm_pkg_dir().join(pkg_file);
    let body = std::fs::read(path).ok()?;
    Some((body, content_type_for(pkg_file)))
}

fn wasm_pkg_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("marbles-native should live under Marbles/")
        .join("demo")
        .join("public")
        .join("pkg")
}

fn content_type_for(path: &str) -> &'static str {
    if path.ends_with(".wasm") {
        "application/wasm"
    } else if path.ends_with(".js") {
        "text/javascript; charset=utf-8"
    } else if path.ends_with(".json") {
        "application/json; charset=utf-8"
    } else {
        "application/octet-stream"
    }
}

async fn write_response(
    writer: &mut tokio::net::tcp::WriteHalf<'_>,
    body: &[u8],
    content_type: &str,
) -> std::io::Result<()> {
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: {content_type}\r\nCache-Control: no-cache\r\nConnection: close\r\n\r\n",
        body.len()
    );
    writer.write_all(response.as_bytes()).await?;
    writer.write_all(body).await
}
