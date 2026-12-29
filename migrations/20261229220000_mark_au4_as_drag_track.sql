-- Mark AU4 (8 Lane Drag) as a drag track and ensure no existing ranking
-- retains ranking_chart_membership rows pointing to it.
UPDATE track
SET is_drag = true
WHERE id = 'AU4';

DELETE FROM ranking_chart_membership
USING chart, track
WHERE ranking_chart_membership.chart_id = chart.id
  AND track.id = chart.track_id
  AND track.is_drag;
