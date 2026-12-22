// Service worker: when the page can't be loaded, shows the cached offline
// page. Nothing else is cached. The server puts `const VERSION` above this, so
// each release installs a fresh copy.
const PREFIX = "shairport-sync-mqtt-client-";
const CACHE = PREFIX + VERSION;
const TIMEOUT_MS = 3000; // away from home, a LAN address may never answer

self.addEventListener("install", (event) => {
  self.skipWaiting();
  event.waitUntil(
    caches
      .open(CACHE)
      .then((cache) => cache.add(new Request("offline", { cache: "reload" }))),
  );
});

self.addEventListener("activate", (event) => {
  // Other apps on the same host share the cache storage: delete only ours.
  event.waitUntil(
    caches
      .keys()
      .then((names) =>
        Promise.all(
          names
            .filter((name) => name.startsWith(PREFIX) && name !== CACHE)
            .map((name) => caches.delete(name)),
        ),
      )
      .then(() => self.clients.claim()),
  );
});

async function load(request) {
  try {
    const response = await fetch(request, {
      signal: AbortSignal.timeout(TIMEOUT_MS),
    });
    // The proxy answers 5xx while the service is down.
    if (response.status < 500) return response;
  } catch {
    // Unreachable.
  }
  const cache = await caches.open(CACHE);
  return (await cache.match("offline")) ?? Response.error();
}

self.addEventListener("fetch", (event) => {
  if (event.request.mode === "navigate") {
    event.respondWith(load(event.request));
  }
});
