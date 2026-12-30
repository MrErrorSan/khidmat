//! Joins the updater (`crates/updater`, Windows only) to Khidmat: its names, keys and folders. Elsewhere the same types
//! with nothing behind them, so the rest of the app is written once (D19).

pub use imp::*;

#[cfg(windows)]
mod imp {
    use crate::platform::{self, elevate};
    pub use updater::{Banner, Check, Started, Updater, View};

    /// `None`: the setup is at work and starts Khidmat when it is done, so exit now.
    pub fn start(open_window: bool) -> Option<Started> {
        updater::start(config(), open_window)
    }

    fn config() -> updater::Config {
        // Both are set only when building for a test on this PC, the feed as http://127.0.0.1:<port>.
        // scripts/release.ps1 refuses such a build.
        let keys = option_env!("KHIDMAT_TEST_KEY").unwrap_or(include_str!("../../update-keys.txt"));
        let test_feed = option_env!("KHIDMAT_TEST_FEED");
        let dirs = platform::dirs();
        updater::Config {
            app: "Khidmat",
            repo: "MrErrorSan/khidmat",
            // The AppId in packaging/windows/Khidmat.iss.
            app_id: "{AA036356-0914-4F7A-8632-AD80231A3559}",
            version: env!("CARGO_PKG_VERSION"),
            keys: keys
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty() && !l.starts_with('#'))
                .collect(),
            state: dirs.config_file.with_file_name("updates.json"),
            downloads: dirs.jobs.with_file_name("update"),
            may_install: || !elevate::job_runs(),
            test_feed,
        }
    }
}

#[cfg(not(windows))]
#[allow(dead_code)]
mod imp {
    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    pub enum Banner {
        #[default]
        None,
        Ready(String),
        Updated(String),
        Failed(String),
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum Check {
        #[default]
        Idle,
        Checking,
        UpToDate,
        Failed,
    }

    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    pub struct View {
        pub banner: Banner,
        pub dismissed: bool,
        pub check: Check,
        pub automatic: bool,
        pub installed: bool,
        pub needs_admin: bool,
    }

    pub struct Started {
        pub open_window: bool,
        view: View,
    }

    pub struct Updater;

    pub fn start(open_window: bool) -> Option<Started> {
        Some(Started {
            open_window,
            view: View::default(),
        })
    }

    impl Started {
        pub fn view(&self) -> &View {
            &self.view
        }
        pub fn run(self, _on_change: impl Fn(View) + Send + 'static) -> Updater {
            Updater
        }
    }

    impl Updater {
        pub fn check(&self) {}
        pub fn restart(&self) {}
        pub fn dismiss(&self) {}
        pub fn set_automatic(&self, _on: bool) {}
    }
}
