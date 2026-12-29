-- Ensure no existing ranking (such as a previously generated demo era)
-- retains ranking_chart_membership rows pointing to a drag track.
-- The underlying charts, hotlaps, and personal bests remain intact.
DELETE FROM ranking_chart_membership
USING chart, track
WHERE ranking_chart_membership.chart_id = chart.id
  AND track.id = chart.track_id
  AND track.is_drag;
