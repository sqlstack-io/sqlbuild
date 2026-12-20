//! The release this process runs, which it records on control events and names on every machine request.

#[cfg(test)]
use crate::releases::constants::TEST_RELEASE;
use dagnet_api::releases::main::release_version::release_version as named_release;
#[cfg(test)]
use dagnet_api::releases::main::set_release_version::set_release_version;

/// This process's release, once its release crate named it. Unit tests name one before any client or server reads it, so every test's clients and servers agree.
pub(crate) fn release_version() -> Option<&'static str> {
    #[cfg(test)]
    set_release_version(TEST_RELEASE);
    named_release()
}
