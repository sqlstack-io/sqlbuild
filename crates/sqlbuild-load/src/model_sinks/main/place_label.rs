//! A place SQLLoad resolves a sink to, as its errors name it.

use sqlload::loader::models::DestinationPlace;

/// `place` as a sink's errors name it: a warehouse table after its connection, as `connection.schema.table`, or a files folder's path or URL.
pub fn place_label(place: &DestinationPlace) -> String {
    match place {
        DestinationPlace::Warehouse { connection, .. } => format!("{connection}.{place}"),
        DestinationPlace::Files { .. } => place.to_string(),
    }
}
