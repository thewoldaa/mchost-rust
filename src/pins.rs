//! Versi yang di-pin untuk beta 0.0.01. Semua diverifikasi terhadap sumber
//! resminya (Fabric meta / Modrinth) saat beta ini dibuat; naik versi =
//! ganti pin di sini + test + tag git baru, bukan upgrade diam-diam.

pub const MCHOST_VERSION: &str = "0.0.04-beta";
pub const MINECRAFT_VERSION: &str = "26.1.2";
pub const FABRIC_LOADER_VERSION: &str = "0.20.1";
pub const FABRIC_INSTALLER_VERSION: &str = "1.1.2";
pub const FABRIC_API_VERSION: &str = "0.155.5+26.1.2";
pub const JAVA_MAJOR_MIN: u32 = 25;

pub const GITHUB_REPO: &str = "thewoldaa/mchost-rust";
pub const USER_AGENT: &str = concat!(
    "mchost/",
    env!("CARGO_PKG_VERSION"),
    " (github.com/thewoldaa/mchost-rust)"
);

pub fn fabric_installer_url() -> String {
    format!(
        "https://maven.fabricmc.net/net/fabricmc/fabric-installer/{0}/fabric-installer-{0}.jar",
        FABRIC_INSTALLER_VERSION
    )
}

pub fn modrinth_fabric_api_url() -> String {
    // %5B = [, %22 = ", dengan game_versions=["26.1.2"] & loaders=["fabric"]
    format!(
        "https://api.modrinth.com/v2/project/fabric-api/version?game_versions=%5B%22{MINECRAFT_VERSION}%22%5D&loaders=%5B%22fabric%22%5D"
    )
}

pub fn github_latest_release_api() -> String {
    format!("https://api.github.com/repos/{GITHUB_REPO}/releases/latest")
}
