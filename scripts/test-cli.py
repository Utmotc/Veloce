"""Exercise the packaged CLI on loopback, with an isolated data directory."""
from hashlib import sha256
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from tempfile import TemporaryDirectory
import os
import re
import sqlite3
import subprocess
import sys
import threading
import time

data = os.urandom(32 * 1024 * 1024)
transferring = threading.Event()
resume = threading.Event()


class Server(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        match = re.fullmatch(r'bytes=(\d+)-(\d+)', self.headers.get('Range', ''))
        start, end = map(int, match.groups()) if match else (0, len(data) - 1)
        self.send_response(206 if match else 200)
        self.send_header('Accept-Ranges', 'bytes')
        self.send_header('ETag', '"one"')
        self.send_header('Content-Length', str(end - start + 1))
        if match:
            self.send_header('Content-Range', f'bytes {start}-{end}/{len(data)}')
        self.end_headers()
        if end > start:
            transferring.set()
            resume.wait(45)
        self.wfile.write(data[start:end+1])


cli = Path(sys.argv[1]).resolve(strict=True)
scratch = Path(__file__).resolve().parents[1] / 'logs'
scratch.mkdir(exist_ok=True)
with TemporaryDirectory(dir=scratch, prefix='veloce-smoke-') as tmp, ThreadingHTTPServer(('127.0.0.1', 0), Server) as server:
    threading.Thread(target=server.serve_forever, daemon=True).start()
    url = f'http://127.0.0.1:{server.server_port}/sample.bin'
    env = dict(os.environ, VELOCE_DATA_DIR=tmp, RUST_LOG='warn')
    original = Path(tmp, 'sample.bin')
    original.write_bytes(b'keep')
    cmd = [cli, 'download', url, '--dir', tmp, '--connections', '4']
    with subprocess.Popen(cmd, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT) as child:
        try:
            assert transferring.wait(35), 'Transfer did not start'
            listed = subprocess.check_output([cli, 'list'], env=env, timeout=15)
            assert b'Running' in listed, listed
            subprocess.check_output([cli, 'probe', url], env=env, timeout=15)
            other = subprocess.run(cmd, env=env, capture_output=True, timeout=15)
            assert other.returncode != 0, 'Two simultaneous schedulers'
            conn = sqlite3.connect(Path(tmp, 'veloce.db'))
            assert conn.execute('select status from tasks').fetchall() == [('running',)]
            conn.close()
        finally:
            resume.set()
            result = child.communicate(timeout=75)[0]
            server.shutdown()
    assert child.returncode == 0, result
    assert original.read_bytes() == b'keep'
    received = Path(tmp, 'sample (1).bin').read_bytes()
    assert sha256(received).digest() == sha256(data).digest()
    print('CLI passed: 32 MiB, SHA-256 matched, existing file preserved, active queries and writer lock verified')
