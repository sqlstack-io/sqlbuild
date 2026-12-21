//! Whether two places SQLLoad resolves sinks to are one destination.

use sqlload::adapters::dispatch::main::dialect::sql_adapter::sql_adapter;
use sqlload::loader::models::DestinationPlace;

/// Whether `left` and `right`, places SQLLoad resolves two sinks to, are one destination: one folder of one files connection, or one table of one warehouse connection (or DuckDB file) of one warehouse kind, its schema and name compared as the warehouse compares them.
pub fn one_destination(left: &DestinationPlace, right: &DestinationPlace) -> bool {
    match (left, right) {
        (
            DestinationPlace::Files { connection, folder },
            DestinationPlace::Files {
                connection: other_connection,
                folder: other_folder,
            },
        ) => connection == other_connection && folder == other_folder,
        (
            DestinationPlace::Warehouse {
                connection,
                warehouse,
                table,
            },
            DestinationPlace::Warehouse {
                connection: other_connection,
                warehouse: other_warehouse,
                table: other,
            },
        ) => {
            let adapter = sql_adapter(*warehouse);
            let one_database = match (&table.database, &other.database) {
                (Some(database), Some(other_database)) => {
                    adapter.names_one_table(database, other_database)
                }
                (database, other_database) => database == other_database,
            };
            connection == other_connection
                && warehouse == other_warehouse
                && one_database
                && adapter.names_one_table(&table.schema, &other.schema)
                && adapter.names_one_table(&table.table, &other.table)
        }
        _ => false,
    }
}
