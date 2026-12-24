// Returns the song that is playing in YouTube Music, or null.
(() => {
  const video = document.querySelector("video");
  const media = navigator.mediaSession.metadata;
  const player = document.getElementById("movie_player");
  const id = player?.getVideoData?.().video_id;
  if (!video || video.paused || !media || !id) return null;
  // An ad is not a song.
  if (player.classList.contains("ad-showing")) return null;
  // The song is still loading.
  if (!video.currentTime || !video.duration) return null;
  return {
    title: media.title,
    artist: media.artist,
    image: media.artwork.at(-1)?.src ?? "",
    url: `https://music.youtube.com/watch?v=${id}`,
    started: Math.round(Date.now() / 1000 - video.currentTime),
    // Live streams have no end.
    duration: Number.isFinite(video.duration) ? Math.round(video.duration) : 0,
  };
})()
