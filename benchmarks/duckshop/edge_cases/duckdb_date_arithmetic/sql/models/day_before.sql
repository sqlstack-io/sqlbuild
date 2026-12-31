MODEL (description "Each day with the amount of the day before it.");

SELECT today.event_date, yesterday.amount AS previous_amount
FROM __ref("days") AS today
LEFT JOIN __ref("days") AS yesterday ON yesterday.event_date = today.event_date - INTERVAL 1 DAY
