-- Profiles no longer feature a YouTube video; drop the stored id.
UPDATE player
SET profile_links = profile_links - 'youtube_video_id'
WHERE profile_links ? 'youtube_video_id';
