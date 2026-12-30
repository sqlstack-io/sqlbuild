MACRO (description "Match an order phase with a fallback", arguments (stage VARCHAR, fallback VARCHAR, phase VARCHAR), returns BOOLEAN);

@sql.matches_phase(COALESCE(@stage, @fallback), @phase)
