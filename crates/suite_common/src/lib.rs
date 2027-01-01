pub mod build_info;
pub mod clean;
pub mod dsp;
pub mod host;
pub mod ids;
pub mod measure;
pub mod midi;
pub mod ui;
pub mod update;

/// Vendor string shared by every plugin in the suite. ASCII, because hosts show it in lists and paths
pub const VENDOR: &str = "Hojt Audio";

/// The brand as it is written
pub const BRAND: &str = "Højte Audio";

/// Where somebody supports Højte: the Ko-fi page the site's Donate key and every editor's
/// ♥ SUPPORT open
pub const SUPPORT_URL: &str = "https://ko-fi.com/hojte";
