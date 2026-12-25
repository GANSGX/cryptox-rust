// Код приложения написан для браузера и обращается к `window` и его событиям.
if (typeof window === "undefined") {
  const events = new EventTarget();
  Object.assign(globalThis, {
    window: globalThis,
    addEventListener: events.addEventListener.bind(events),
    removeEventListener: events.removeEventListener.bind(events),
    dispatchEvent: events.dispatchEvent.bind(events),
  });
}
