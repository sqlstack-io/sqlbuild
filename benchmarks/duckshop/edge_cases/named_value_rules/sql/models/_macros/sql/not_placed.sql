MACRO (description "Filter orders", arguments (stage VARCHAR), returns BOOLEAN);
@sql.negate_flag(@stage = 'PLACED')
