MODEL (description "Each day a year later.");

SELECT date_add(event_date, INTERVAL 1 YEAR) AS next_year FROM __ref("days")
