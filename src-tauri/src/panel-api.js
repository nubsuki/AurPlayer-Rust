// Panels load this as `aurplayer.js`. `ui/main.js` answers its messages.
const aurplayer = (() => {
  const waiting = new Map();
  let lastId = 0;

  const ask = (type, data) => new Promise((resolve, reject) => {
    waiting.set(++lastId, { resolve, reject });
    parent.postMessage({ type, id: lastId, ...data }, "*");
  });

  addEventListener("message", ({ source, data }) => {
    if (source !== parent || !waiting.has(data.id)) return;
    const { resolve, reject } = waiting.get(data.id);
    waiting.delete(data.id);
    if (data.error) reject(new Error(data.error));
    else resolve(data.result);
  });

  return {
    // Replaces the plugin's own script and card details.
    update: ({ script, details }) => ask("update", { script, details }),
    // What the plugin's script shared with `aurplayer.share`.
    loadShared: () => ask("load_shared"),
    // Sends an object to the plugin's script, see `aurplayer.onTell`.
    tell: (message) => ask("tell", { message }),
    // Private settings, kept in the app. The YouTube page cannot read them.
    loadSettings: () => ask("load_settings"),
    saveSettings: (settings) => ask("save_settings", { settings }),
  };
})();

// Keeps the frame as tall as the panel.
new ResizeObserver(() => {
  parent.postMessage({ type: "resize", height: document.documentElement.offsetHeight }, "*");
}).observe(document.documentElement);
