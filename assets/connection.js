// Shows "Server unreachable" while there is no live connection to the server,
// and recovers by itself. Used by the page and by the cached offline page,
// where the message is visible from the start.
(() => {
  const CHECK_MS = 3000;
  const GRACE_MS = 5000; // hides a service restart
  const SILENT_MS = 40000; // the server sends something at least every 15 s

  const message = document.querySelector(".unreachable");
  let source; // the current EventSource
  let heard; // when it last delivered anything
  let downSince = null;
  let probing = false;

  function alive() {
    heard = Date.now();
    downSince = null;
    message.hidden = true;
  }

  async function reloadWhenReachable() {
    if (probing) return;
    probing = true;
    try {
      const response = await fetch("./", {
        cache: "no-store",
        signal: AbortSignal.timeout(CHECK_MS),
      });
      // The stream may have come back in the meantime.
      if (response.ok && !message.hidden) location.replace("./");
    } catch {
      // Still unreachable.
    } finally {
      probing = false;
    }
  }

  function check() {
    if (document.hidden) return;
    if (!message.hidden) {
      reloadWhenReachable();
      return;
    }
    if (!source) return;
    const now = Date.now();
    const open = source.readyState === EventSource.OPEN;
    if (downSince === null && (!open || now - heard > SILENT_MS)) {
      downSince = now;
      if (open) {
        // iOS can leave a stream that died in the background looking open,
        // with no error event. Closing it and raising the error makes the
        // htmx extension connect again.
        source.close();
        source.dispatchEvent(new Event("error"));
      }
    } else if (downSince !== null && now - downSince > GRACE_MS) {
      message.hidden = false;
      reloadWhenReachable();
    }
  }

  if (window.htmx?.createEventSource) {
    const create = htmx.createEventSource;
    htmx.createEventSource = (url) => {
      source = create(url);
      source.addEventListener("open", alive);
      source.addEventListener("ping", alive);
      return source;
    };
    document.addEventListener("htmx:sseMessage", alive);
  }

  // Needs HTTPS (or localhost); without it there is no offline page.
  if (message.hidden) navigator.serviceWorker?.register("sw.js");

  document.addEventListener("visibilitychange", () => {
    // Time in the background doesn't count towards the grace period.
    if (downSince !== null) downSince = Date.now();
    check();
  });
  setInterval(check, CHECK_MS);
})();
