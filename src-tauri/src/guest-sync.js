// Keeps a guest's player on the host's song, and locks the controls.
// "asleep" means that the page must be visible once before the song can load.
({ id, position, playing, way }) => {
  const app = document.querySelector("ytmusic-app");
  const player = document.getElementById("movie_player");
  const video = document.querySelector("video");

  if (!window.__aurplayerUnlock) {
    const style = document.createElement("style");
    style.textContent = `
      ytmusic-player-bar :is(.previous-button, .next-button, #play-pause-button, #progress-bar,
      .shuffle, .repeat, .captions, .dislike, .menu) { pointer-events: none !important; opacity: 0.35 !important; }`;
    document.head.append(style);

    const keys = [" ", "k", "j", "l", "arrowleft", "arrowright"];
    const blockKeys = (event) => {
      if (event.target.closest?.("input, textarea, [contenteditable]")) return;
      const key = event.key.toLowerCase();
      if (keys.includes(key) || (event.shiftKey && ["n", "p"].includes(key))) {
        event.preventDefault();
        event.stopImmediatePropagation();
      }
    };
    // Clicking the video would pause it.
    const blockVideo = (event) => {
      if (event.target.closest?.("#song-media-window, video")) event.stopImmediatePropagation();
    };
    addEventListener("keydown", blockKeys, true);
    addEventListener("click", blockVideo, true);

    window.__aurplayerUnlock = () => {
      style.remove();
      removeEventListener("keydown", blockKeys, true);
      removeEventListener("click", blockVideo, true);
      const video = document.querySelector("video");
      if (video) video.playbackRate = 1;
      delete window.__aurplayerUnlock;
    };
  }

  if (!app || !player?.getVideoData) return "loading";
  // Wait for our own ad to finish.
  if (player.classList.contains("ad-showing")) return "ad";

  if (player.getVideoData()?.video_id !== id) {
    if (!way) return "waiting";
    if (way === "app") {
      // Same as clicking a song.
      const endpoint = {
        clickTrackingParams: "",
        commandMetadata: { webCommandMetadata: { url: `/watch?v=${id}` } },
        watchEndpoint: { videoId: id },
      };
      app.dispatchEvent(new CustomEvent("yt-navigate", {
        detail: { endpoint, replace: false },
        bubbles: true,
        composed: true,
      }));
    } else if (way === "page") {
      // Skips the "Leave site?" question.
      addEventListener("beforeunload", (event) => event.stopImmediatePropagation(), true);
      location.assign(`/watch?v=${id}`);
    } else {
      player.loadVideoById(id);
    }
    return "opening";
  }

  if (!video?.duration) return document.hidden ? "asleep" : "loading";
  if (playing && video.paused) video.play().catch(() => {});
  if (!playing && !video.paused) video.pause();

  const difference = video.currentTime - position;
  if (Math.abs(difference) > 2 || (!playing && Math.abs(difference) > 0.5)) {
    video.playbackRate = 1;
    player.seekTo(position, true);
    // Seeking can start a paused song.
    if (!playing) video.pause();
  } else if (Math.abs(difference) > 0.3) {
    // Catch up without a jump.
    video.playbackRate = difference > 0 ? 0.95 : 1.05;
  } else {
    video.playbackRate = 1;
  }
  return "ok";
}
