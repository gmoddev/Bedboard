#![cfg_attr(windows, windows_subsystem = "windows")]
#![allow(non_snake_case)]
#[cfg(all(feature = "development-api", feature = "hosted"))]
compile_error!("Select one statistics provider per build.");
pub const HOSTED: bool = cfg!(feature = "hosted");
pub const STATS: bool = DEVELOPMENT_API || HOSTED;
pub const SERVICE_HOST: &str = match option_env!("BEDBOARD_SERVICE_HOST") {
    Some(Host) if HOSTED => Host,
    _ => "",
};
pub const DEVELOPMENT_API: bool = cfg!(feature = "development-api");
const APP_ID: &str = "Bedboard";
const APP_NAME: &str = "Bedboard";
const APP_REPOSITORY: &str = "gmoddev/Bedboard";
const APP_MANIFEST: &str = "Qck.Bedboard";

fn main() {
    #[cfg(windows)]
    {
        let App = qck_native_app::AppIdentity::New(APP_ID, APP_NAME, APP_REPOSITORY, APP_MANIFEST)
            .expect("Static app identity");
        qck_native_app::Windows::QuietErrors(App.clone());
        if let Err(Error) = Native::Run(App.clone()) {
            if let Ok(Directory) = App.DataDirectory() {
                let _ = qck_native_app::Storage::Log(&Directory, App.Id(), "UI", &Error);
            }
            std::process::exit(1);
        }
    }
    #[cfg(not(windows))]
    eprintln!("[Bedboard:UI] This app requires Windows.");
}

#[cfg(windows)]
mod Board;
#[cfg(windows)]
mod Bridge;
mod Config;
mod Mark;
#[cfg(windows)]
mod Native;
#[cfg(windows)]
mod Network;
#[cfg(windows)]
mod Paint;
mod Protocol;
#[cfg(windows)]
mod Runtime;
#[cfg(windows)]
mod Saved;
#[cfg(windows)]
mod Service;
use bedboard_shared::Stats;
#[cfg(windows)]
mod Vault;
#[cfg(windows)]
mod View;
