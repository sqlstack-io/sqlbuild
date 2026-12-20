//! The release header and release SQLBuild's clients name on every machine request.

use dagnet_api::api::models::ClientRelease;

use crate::releases::constants::VERSION_HEADER;
use crate::releases::main::release_version::release_version;

/// SQLBuild's `x-sqlbuild-version` header, with this process's release once its release crate named it.
#[must_use]
pub fn client_release() -> ClientRelease {
    ClientRelease {
        header: VERSION_HEADER,
        version: release_version(),
    }
}
