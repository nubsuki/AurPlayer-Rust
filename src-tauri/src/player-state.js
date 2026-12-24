// Returns what the mini player shows, or null if no song is loaded.
(() => {
  const video = document.querySelector("video");
  const media = navigator.mediaSession.metadata;
  if (!video || !media) return null;
  const player = document.getElementById("movie_player");
  const like = document.querySelector("ytmusic-player-bar ytmusic-like-button-renderer");
  return {
    id: player?.getVideoData?.().video_id ?? "",
    title: media.title,
    artist: media.artist,
    image: media.artwork.at(-1)?.src ?? "",
    position: video.currentTime,
    // Live streams have no end.
    duration: Number.isFinite(video.duration) ? video.duration : 0,
    playing: !video.paused,
    ad: player?.classList.contains("ad-showing") ?? false,
    liked: like?.getAttribute("like-status") === "LIKE",
  };
})()
