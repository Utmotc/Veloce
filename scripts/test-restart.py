"""Exercise crash recovery against a loopback server with a synthetic session."""
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from tempfile import TemporaryDirectory
from urllib.request import build_opener, ProxyHandler, Request
import hashlib
import json
import os
import re
import socket
import sqlite3
import subprocess
import sys
import threading
import time

cli = Path(sys.argv[1]).resolve(strict=True)
data = os.urandom(64 * 1024 * 1024)
session = 'example=test-session-123'
initial = True
resumed = []


class Source(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        if self.headers.get('Cookie') != session:
            self.send_error(403)
            return
        match = re.fullmatch(r'bytes=(\d+)-(\d+)', self.headers.get('Range', ''))
        a, b = map(int, match.groups()) if match else (0, len(data) - 1)
        slow = initial
        if not slow and b > a:
            resumed.append((a, b))
        self.send_response(206 if match else 200)
        self.send_header('Accept-Ranges', 'bytes')
        self.send_header('ETag', '"stable"')
        self.send_header('Content-Length', str(b - a + 1))
        if match:
            self.send_header('Content-Range', f'bytes {a}-{b}/{len(data)}')
        self.end_headers()
        try:
            for i in range(a, b + 1, 65536):
                self.wfile.write(data[i:min(i + 65536, b + 1)])
                if slow and b > a:
                    time.sleep(.025)
        except ConnectionError:
            pass


def daemon():
    with socket.socket() as sock:
        sock.bind(('127.0.0.1', 0))
        port = sock.getsockname()[1]
    child = subprocess.Popen([cli, 'serve', '--port', str(port)], env=env,
                             stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    try:
        address = token = None
        for line in child.stdout:
            if b'  REST ' in line:
                address = line.split()[-1].decode()
            if b'  Token ' in line:
                token = line.split()[-1].decode()
                break
        assert address and token, 'Daemon did not start'
        opener = build_opener(ProxyHandler({}))

        def api(suffix='', body=None):
            req = Request(address + suffix, data=json.dumps(body).encode() if body is not None else None,
                          headers={'Content-Type': 'application/json', 'X-Veloce-Token': token})
            with opener.open(req, timeout=20) as resp:
                raw = resp.read()
                assert session.encode() not in raw
                return json.loads(raw)
        return child, api
    except BaseException:
        child.kill()
        child.wait()
        raise


scratch = Path(__file__).resolve().parents[1] / 'logs'
scratch.mkdir(exist_ok=True)
with TemporaryDirectory(dir=scratch, prefix='veloce-resume-') as tmp, ThreadingHTTPServer(('127.0.0.1', 0), Source) as server:
    env = dict(os.environ, VELOCE_DATA_DIR=tmp, RUST_LOG='warn')
    threading.Thread(target=server.serve_forever, daemon=True).start()
    child, api = daemon()
    try:
        task = api(body={'url': f'http://127.0.0.1:{server.server_port}/resume.bin',
                         'saveDir': tmp, 'maxConnections': 4, 'headers': {'Cookie': session}})
        key = '/' + task['id']
        db = sqlite3.connect(Path(tmp, 'veloce.db'))
        try:
            for _ in range(100):
                time.sleep(.1)
                done = db.execute('SELECT sum(current_byte - start_byte) FROM task_segments').fetchone()[0]
                if done and done > 1024 * 1024:
                    break
            assert done and done < len(data)
            assert db.execute('SELECT headers_json FROM tasks').fetchone()[0].startswith('enc:v1:')
        finally:
            db.close()
    finally:
        child.kill()
        child.wait(timeout=15)
    initial = False
    child, api = daemon()
    try:
        assert api(key)['status'] == 'paused'
        api(key + '/resume', {})
        for _ in range(300):
            time.sleep(.1)
            status = api(key)['status']
            if status in ('completed', 'failed'):
                break
        assert status == 'completed', status
        assert resumed and min(a for a, b in resumed) > 0, resumed
        assert hashlib.sha256(Path(tmp, 'resume.bin').read_bytes()).digest() == hashlib.sha256(data).digest()
        print('64 MiB crash recovery passed, saved bytes:', done, 'first resumed byte:', min(a for a, b in resumed))
    finally:
        child.kill()
        child.wait(timeout=15)
        server.shutdown()
