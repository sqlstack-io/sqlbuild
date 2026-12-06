FUNCTION (description "The broken model's ids from a floor.", arguments (floor_id INTEGER), returns table (id INTEGER),);

SELECT id FROM __ref("broken_model") WHERE id >= floor_id
