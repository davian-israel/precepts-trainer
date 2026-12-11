// Minimal service worker so the app can be installed to the home screen.
// It does not cache answers: the app needs the server to schedule reviews.
self.addEventListener("install", () => self.skipWaiting());
self.addEventListener("activate", (e) => e.waitUntil(self.clients.claim()));
self.addEventListener("fetch", () => {});
