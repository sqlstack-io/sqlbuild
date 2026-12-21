/// What a development request's `Host` and `Origin` may say, in lower case.
#[derive(Clone, Debug)]
pub struct DevelopmentAuthorities {
    pub hosts: Vec<String>,
    pub origins: Vec<String>,
}
/// One file of the built web UI, embedded at compile time and served at `path`.
#[derive(Debug)]
pub struct UiAsset {
    pub path: &'static str,
    pub body: &'static [u8],
}
