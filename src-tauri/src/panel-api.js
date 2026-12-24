// Panels load this as `aurplayer.js`. `ui/main.js` answers its messages.
const aurplayer = {
  // Replaces the plugin's own script and card details.
  update: ({ script, details }) => new Promise((resolve, reject) => {
    addEventListener("message", ({ source, data }) => {
      if (source !== parent) return;
      if (data.error) reject(new Error(data.error));
      else resolve();
    }, { once: true });
    parent.postMessage({ type: "update", script, details }, "*");
  }),
};

// Keeps the frame as tall as the panel.
new ResizeObserver(() => {
  parent.postMessage({ type: "resize", height: document.documentElement.offsetHeight }, "*");
}).observe(document.documentElement);
