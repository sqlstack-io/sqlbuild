# A cursor_start written with a UTC offset

`raw_events` holds timestamps in UTC. Two append models read it from the same instant written two
ways: `events_from_eight_utc` starts at `03:00:00-05:00`, which is 08:00 UTC, and
`events_from_seven_utc` starts at `12:00:00+05:00`, which is 07:00 UTC.

Tests build with events at 05:00 and 07:00, then add events at 07:30, 09:00, 11:00 and 20:00 and
build again. Each model holds only the events at or after its start: `events_from_eight_utc` the
three from 09:00, and `events_from_seven_utc` the 07:00 event, which the second build appends again
as the latest minute, and everything after it. A start whose offset is dropped anywhere loads from
03:00 or 12:00 instead.
