use dagnet_server::api::models::UiAsset;
#[cfg(feature = "ui")]
include!(concat!(env!("OUT_DIR"), "/ui_assets.rs"));
#[cfg(not(feature = "ui"))]
pub(crate) static UI_ASSETS: &[UiAsset] = &[];
