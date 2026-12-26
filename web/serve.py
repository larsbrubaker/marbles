#!/usr/bin/env python3
"""Serves Marbles to this computer and to phones on the same Wi-Fi.

A phone gives its motion sensor only to an https page, so this serves https with a certificate it
makes for itself (kept in web/.cert, never committed). The phone will warn that it does not know
the certificate: choose to go on. Usage: python3 web/serve.py [port]    (build.sh first)
"""
import functools
import http.server
import pathlib
import socket
import ssl
import subprocess
import sys

WEB = pathlib.Path(__file__).resolve().parent
DIST = WEB / "dist"
PORT = int(sys.argv[1]) if len(sys.argv) > 1 else 8443


def address():
    """This computer's address on the local network."""
    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as s:
        try:
            s.connect(("192.0.2.1", 9))  # Sends nothing; only picks the way out.
            return s.getsockname()[0]
        except OSError:
            return "127.0.0.1"


def certificate(ip):
    """A certificate for `ip`, made again whenever the address changes."""
    folder = WEB / ".cert"
    folder.mkdir(exist_ok=True)
    cert, key = folder / f"{ip}.pem", folder / f"{ip}.key"
    if not cert.exists():
        subprocess.run(
            ["openssl", "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "365",
             "-subj", "/CN=marbles", "-keyout", key, "-out", cert,
             "-addext", f"subjectAltName=IP:{ip},IP:127.0.0.1,DNS:localhost",
             "-addext", "extendedKeyUsage=serverAuth"],
            check=True, capture_output=True)
        key.chmod(0o600)
    return cert, key


class Page(http.server.SimpleHTTPRequestHandler):
    """The built page, and nothing else in the folder."""

    def translate_path(self, path):
        clean = path.split("?")[0].split("#")[0]
        if clean in ("/", "/index.html"):
            return str(DIST / "index.html")
        file = (DIST / clean.lstrip("/")).resolve()
        built = file.is_file() and file.is_relative_to(DIST)
        return str(file if built else DIST / "not-served")

    def end_headers(self):
        self.send_header("Cache-Control", "no-store")
        super().end_headers()

    def log_message(self, *args):
        pass


if __name__ == "__main__":
    if not (DIST / "pkg/marbles_web_bg.wasm").exists():
        sys.exit("Nothing is built yet: run web/build.sh first")
    ip = address()
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    context.load_cert_chain(*certificate(ip))
    server = http.server.ThreadingHTTPServer(("0.0.0.0", PORT), functools.partial(Page))
    # The handshake happens in each connection's own thread, so a phone stuck on the
    # certificate warning cannot hold up the rest.
    server.socket = context.wrap_socket(server.socket, server_side=True,
                                        do_handshake_on_connect=False)
    print(f"On this computer:           https://localhost:{PORT}")
    print(f"On a phone on this Wi-Fi:   https://{ip}:{PORT}", flush=True)
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
