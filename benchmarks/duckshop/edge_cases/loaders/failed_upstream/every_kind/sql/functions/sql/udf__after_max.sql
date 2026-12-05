FUNCTION (description "The broken model's largest id plus a value.", arguments (value INTEGER), returns INTEGER,);

value + (SELECT max(id) FROM __ref("broken_model"))
