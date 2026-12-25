// Makes the `aurplayer` object for a plugin's script, see `wrap` in `plugins.rs`.
(plugin, server) => ({
  // Shows a short text on the plugin's card.
  setStatus: (text) => { (window.__aurplayerStatus ??= {})[plugin] = String(text); },
  // Lets the plugin's panel read this data.
  share: (data) => { (window.__aurplayerShared ??= {})[plugin] = data; },
  // Runs when the plugin's panel calls `aurplayer.tell`.
  onTell: (listener) => { (window.__aurplayerListeners ??= {})[plugin] = listener; },
  // Posts to the user's server, and gives back its `status` and `body`.
  send: async (path, body) => {
    const request = { method: "POST", body: JSON.stringify({ plugin, path, body }) };
    const { result, error } = await (await fetch(server, request)).json();
    if (error !== undefined) throw new Error(error);
    return result;
  },
})
