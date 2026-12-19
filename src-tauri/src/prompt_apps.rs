use anyhow::{ensure, Result};
use percent_encoding::{utf8_percent_encode, NON_ALPHANUMERIC};
use serde::{Deserialize, Serialize};
use sops_core::documents::likely_sensitive;

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PromptApp {
    T3Code,
    ClaudeCode,
    ChatGpt,
    Claude,
}

const APPS: [PromptApp; 4] = [
    PromptApp::T3Code,
    PromptApp::ClaudeCode,
    PromptApp::ChatGpt,
    PromptApp::Claude,
];
const TOO_LONG: &str = "This prompt is too long for an app link. Copy and paste it instead.";

pub fn available() -> Vec<PromptApp> {
    APPS.into_iter()
        .filter(|app| native::installed(*app))
        .collect()
}

impl PromptApp {
    fn base(self) -> &'static str {
        match self {
            Self::T3Code => "t3code://new?prompt=",
            Self::ClaudeCode => "claude://code/new?q=",
            Self::Claude => "claude://claude.ai/new?q=",
            Self::ChatGpt => "codex://new?prompt=",
        }
    }

    fn link(self, text: &str) -> Result<String> {
        ensure!(text.encode_utf16().count() <= 8_000, "{TOO_LONG}");
        ensure!(
            !text.contains('\0') && !likely_sensitive(text),
            "This looks like it may contain private credentials. Check the text before copying it."
        );
        let url = format!(
            "{}{}",
            self.base(),
            utf8_percent_encode(text, NON_ALPHANUMERIC)
        );
        ensure!(url.len() <= 30_000, "{TOO_LONG}");
        Ok(url)
    }

    pub fn open(self, text: &str) -> Result<()> {
        let url = self.link(text)?;
        ensure!(
            native::installed(self) && native::open(self, &url),
            "SOPs couldn’t open that app. Copy the prompt and paste it into a new chat."
        );
        Ok(())
    }

    #[cfg(any(target_os = "linux", windows))]
    fn scheme(self) -> &'static str {
        self.base().split_once(':').unwrap().0
    }

    #[cfg(any(target_os = "linux", windows))]
    fn accepts(self, executable: &str) -> bool {
        let name = std::path::Path::new(executable)
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy();
        let name: String = name
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .map(|c| c.to_ascii_lowercase())
            .collect();
        match self {
            Self::T3Code => matches!(name.as_str(), "t3code" | "t3codebeta"),
            Self::Claude | Self::ClaudeCode => matches!(name.as_str(), "claude" | "claudedesktop"),
            Self::ChatGpt => matches!(name.as_str(), "codex" | "chatgpt"),
        }
    }
}

#[cfg(target_os = "macos")]
mod native {
    use super::PromptApp;
    use objc2_app_kit::NSWorkspace;
    use objc2_foundation::{NSBundle, NSString, NSURL};

    pub fn installed(app: PromptApp) -> bool {
        let expected = match app {
            PromptApp::T3Code => "com.t3tools.t3code",
            PromptApp::ClaudeCode | PromptApp::Claude => "com.anthropic.claudefordesktop",
            PromptApp::ChatGpt => "com.openai.codex",
        };
        NSURL::URLWithString(&NSString::from_str(app.base()))
            .and_then(|url| NSWorkspace::sharedWorkspace().URLForApplicationToOpenURL(&url))
            .and_then(|handler| NSBundle::bundleWithURL(&handler))
            .and_then(|bundle| bundle.bundleIdentifier())
            .is_some_and(|id| id.to_string() == expected)
    }

    pub fn open(_: PromptApp, link: &str) -> bool {
        NSURL::URLWithString(&NSString::from_str(link))
            .is_some_and(|url| NSWorkspace::sharedWorkspace().openURL(&url))
    }
}

#[cfg(target_os = "linux")]
mod native {
    use super::PromptApp;
    use gio::{prelude::AppInfoExt, AppInfo, AppLaunchContext};

    fn handler(app: PromptApp) -> Option<AppInfo> {
        AppInfo::default_for_uri_scheme(app.scheme()).filter(|info| {
            info.executable()
                .is_some_and(|path| app.accepts(&path.to_string_lossy()))
        })
    }

    pub fn installed(app: PromptApp) -> bool {
        handler(app).is_some()
    }

    pub fn open(app: PromptApp, link: &str) -> bool {
        handler(app)
            .is_some_and(|info| info.launch_uris(&[link], None::<&AppLaunchContext>).is_ok())
    }
}

#[cfg(windows)]
mod native {
    use super::PromptApp;
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::UI::{
        Shell::{AssocQueryStringW, ShellExecuteW, ASSOCF_IS_PROTOCOL, ASSOCSTR_EXECUTABLE},
        WindowsAndMessaging::SW_SHOWNORMAL,
    };

    fn wide(value: &str) -> Vec<u16> {
        value.encode_utf16().chain(Some(0)).collect()
    }

    pub fn installed(app: PromptApp) -> bool {
        let mut buffer = vec![0u16; 32768];
        let mut size = buffer.len() as u32;
        let result = unsafe {
            AssocQueryStringW(
                ASSOCF_IS_PROTOCOL,
                ASSOCSTR_EXECUTABLE,
                wide(app.scheme()).as_ptr(),
                null(),
                buffer.as_mut_ptr(),
                &mut size,
            )
        };
        result == 0
            && size > 1
            && app.accepts(&String::from_utf16_lossy(&buffer[..size as usize - 1]))
    }

    pub fn open(_: PromptApp, link: &str) -> bool {
        let result = unsafe {
            ShellExecuteW(
                null_mut(),
                null(),
                wide(link).as_ptr(),
                null(),
                null(),
                SW_SHOWNORMAL,
            )
        };
        result as isize > 32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_draft_has_one_literal_prompt_and_no_executable_options() -> Result<()> {
        let text = "Cut 1 + 2?\n&repo=other#3 &path=/%23 \"🎬\"";
        for app in APPS {
            let url = tauri::Url::parse(&app.link(text)?)?;
            let pairs = url.query_pairs().collect::<Vec<_>>();
            assert_eq!(pairs.len(), 1);
            assert_eq!(pairs[0].1, text);
            assert!(url.fragment().is_none());
        }
        assert!(PromptApp::T3Code.link(&"a".repeat(8001)).is_err());
        assert!(PromptApp::ChatGpt.link("password=example1234").is_err());
        Ok(())
    }
}
