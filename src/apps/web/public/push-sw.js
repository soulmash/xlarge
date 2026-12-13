// A notice that arrived while this page was closed (spec 178, B47).
// The server already wrote the words. This file only shows them.

self.addEventListener("push", (event) => {
  let title = "";
  let body = "";
  try {
    const data = event.data ? event.data.json() : {};
    title = typeof data.title === "string" ? data.title : "";
    body = typeof data.body === "string" ? data.body : "";
  } catch {
    title = "";
  }
  event.waitUntil(self.registration.showNotification(title || " ", { body }));
});

self.addEventListener("notificationclick", (event) => {
  event.notification.close();
  event.waitUntil(self.clients.openWindow("/"));
});
