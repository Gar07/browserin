"""Measure content-rule scope with a warm cache and service worker on loopback."""

from collections import Counter
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import subprocess
import sys
import tempfile
import threading
from urllib.parse import parse_qs, urlsplit


PAGE = """<!doctype html><title>Browserin network fixture</title>
<script>
const stage = location.pathname.slice(1);
const fetchText = async (path, options) => {
    try { return await (await fetch(path, options)).text(); }
    catch (_) { return 'blocked'; }
};

const fetchFromWorker = phase => {
    const worker = navigator.serviceWorker?.controller;
    if (!worker) return Promise.resolve('unavailable');
    return new Promise(resolve => {
        const channel = new MessageChannel();
        const timeout = setTimeout(() => {
            channel.port1.close();
            resolve('timeout');
        }, 5000);
        channel.port1.onmessage = event => {
            clearTimeout(timeout);
            channel.port1.close();
            resolve(event.data);
        };
        worker.postMessage(phase, [channel.port2]);
    });
};

window.measureNetwork = async phase => {
    const cacheOptions = {cache: 'force-cache', headers: {'X-Fixture-Phase': phase}};
    const cache = await fetchText('/cached', cacheOptions);
    const replay = phase === 'warm' ? await fetchText('/cached', cacheOptions) : null;
    const worker = await fetchText('/worker-source?phase=' + phase, {cache: 'no-store'});
    const fresh = await fetchText('/fresh?phase=' + phase, {cache: 'no-store'});
    const background = await fetchFromWorker(phase);
    const session = localStorage.getItem('network-test') === 'shared' &&
        document.cookie.includes('network-test=shared');
    document.title = 'Browserin network ' + phase + ' ' + JSON.stringify({
        cache, replay, worker, fresh, background, session,
        controlled: Boolean(navigator.serviceWorker?.controller)
    });
};

(async () => {
    if (stage === 'warm') {
        localStorage.setItem('network-test', 'shared');
        document.cookie = 'network-test=shared; Path=/; SameSite=Lax';
        if (navigator.serviceWorker && !navigator.serviceWorker.controller) {
            try {
                await Promise.race([
                    new Promise((resolve, reject) => {
                        navigator.serviceWorker.addEventListener('controllerchange', resolve, {once: true});
                        navigator.serviceWorker.register('/worker.js').catch(reject);
                    }),
                    new Promise(resolve => setTimeout(resolve, 3000))
                ]);
            } catch (_) { /* Worker availability is recorded separately. */ }
        }
    }
    await window.measureNetwork(stage);
})();
</script>"""

WORKER = """self.addEventListener('install', event => event.waitUntil(self.skipWaiting()));
self.addEventListener('activate', event => event.waitUntil(self.clients.claim()));
self.addEventListener('fetch', event => {
    if (new URL(event.request.url).pathname === '/worker-source') {
        event.respondWith(new Response('worker', {headers: {'Cache-Control': 'no-store'}}));
    }
});
self.addEventListener('message', event => {
    const phase = event.data;
    if (!['warm', 'blocked', 'observer', 'reset', 'observer-reset'].includes(phase) || !event.ports.length) return;
    event.waitUntil(fetch('/worker-network?phase=' + phase, {cache: 'no-store'})
        .then(response => response.text())
        .then(result => event.ports[0].postMessage(result), () => event.ports[0].postMessage('blocked')));
});"""


class Fixture(BaseHTTPRequestHandler):
    protocol_version = 'HTTP/1.1'

    def do_GET(self):
        parsed = urlsplit(self.path)
        path = parsed.path
        phase = parse_qs(parsed.query).get('phase', [''])[0]
        mime, cache = 'text/plain', 'no-store'
        if path in {'/warm', '/observer'}:
            mime, body = 'text/html', PAGE
        elif path == '/worker.js':
            mime, body = 'application/javascript', WORKER
        elif path == '/cached':
            phase = self.headers.get('X-Fixture-Phase', '')
            cache, body = 'public, max-age=3600', 'cache-fixture'
        elif path in {'/fresh', '/worker-source', '/worker-network'}:
            body = 'network'
        else:
            self.send_error(404)
            return
        with self.server.lock:
            self.server.hits[path, phase] += 1
        encoded = body.encode('utf-8')
        self.send_response(200)
        self.send_header('Content-Type', mime + '; charset=utf-8')
        self.send_header('Cache-Control', cache)
        self.send_header('Content-Length', str(len(encoded)))
        self.end_headers()
        self.wfile.write(encoded)

    def log_message(self, *_):
        pass


def main():
    with (
        tempfile.TemporaryDirectory(prefix='browserin-network-scope-') as data,
        ThreadingHTTPServer(('127.0.0.1', 0), Fixture) as server,
    ):
        server.lock = threading.Lock()
        server.hits = Counter()
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            run = subprocess.run(
                [sys.argv[1], str(server.server_port), data, 'network'],
                check=True, stdout=subprocess.PIPE, text=True, timeout=65,
            )
            records = {}
            for line in run.stdout.splitlines():
                if line.startswith('Browserin network '):
                    phase, payload = line.removeprefix('Browserin network ').split(' ', 1)
                    records[phase] = json.loads(payload)
            with server.lock:
                hits = dict(server.hits)
            print(f'WebKit results: {records}\nHTTP requests: {hits}')
            if set(records) != {'warm', 'blocked', 'observer', 'reset', 'observer-reset'}:
                raise RuntimeError('Incomplete network probe')
            if any(not row['session'] for row in records.values()):
                raise RuntimeError('The shared profile cookie or storage was lost')
            if any(not row['controlled'] for row in records.values()):
                raise RuntimeError('The service worker did not control both views throughout the probe')
            warm = records['warm']
            if warm['cache'] != 'cache-fixture' or warm['replay'] != 'cache-fixture':
                raise RuntimeError('The cache fixture did not serve the priming requests')
            cache_reused = hits.get(('/cached', 'warm')) == 1
            print(f'Warm HTTP cache reuse observed: {cache_reused}; worker controlled the page: {warm["controlled"]}')
            if records['blocked']['fresh'] != 'blocked' or any(
                phase == 'blocked' and path != '/worker-network' for path, phase in hits
            ):
                raise RuntimeError('A monitored HTTP request escaped the enabled content rule')
            for phase in ('warm', 'observer', 'reset', 'observer-reset'):
                if records[phase]['fresh'] != 'network' or hits.get(('/fresh', phase)) != 1:
                    raise RuntimeError(f'The {phase} connection did not behave normally')
                if records[phase]['worker'] != 'worker' or hits.get(('/worker-source', phase), 0):
                    raise RuntimeError(f'The {phase} fetch did not use the service worker response')
            for phase, row in records.items():
                requests = hits.get(('/worker-network', phase), 0)
                allowed = {'network', 'blocked'} if phase in {'blocked', 'observer'} else {'network'}
                if row['background'] not in allowed or requests != (row['background'] == 'network'):
                    raise RuntimeError(f'The worker network result did not match the server at {phase}')
            print(f'Companion service worker HTTP while the other view was filtered: {records["observer"]["background"]}')
        finally:
            server.shutdown()


if __name__ == '__main__':
    main()
