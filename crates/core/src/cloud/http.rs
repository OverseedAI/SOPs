use super::crypto::Credentials;
use anyhow::{anyhow, bail, ensure, Result};
use reqwest::{blocking::Client, redirect, Method, StatusCode};
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::{io::Read, time::Duration};

const OFFLINE: &str =
    "Couldn’t reach private sync. Check your connection and try again. You can still work locally.";
const INVALID: &str = "The sync service returned an unexpected response. Try again later.";
const LIMIT: u64 = 9 * 1024 * 1024;

pub(super) struct Service {
    client: Client,
    base: String,
}

impl Service {
    pub fn new(origin: &str) -> Result<Self> {
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let client = Client::builder()
            .redirect(redirect::Policy::none())
            .referer(false)
            .connect_timeout(Duration::from_secs(7))
            .timeout(Duration::from_secs(30))
            .build()
            .map_err(|_| anyhow!(OFFLINE))?;
        Ok(Self {
            client,
            base: format!("{origin}/v1/"),
        })
    }

    pub fn wrapped_key(&self, workspace: &str, code: &str) -> Result<String> {
        let data = serde_json::json!({"workspace":workspace,"code":code});
        let result: Value = self.send(Method::POST, "open", None, Some(&data))?;
        result["wrapped"]
            .as_str()
            .filter(|value| value.len() == 96)
            .map(str::to_owned)
            .ok_or_else(|| anyhow!(INVALID))
    }

    pub fn enroll(&self, data: &Value) -> Result<bool> {
        let result: Value = self.send(Method::POST, "enroll", None, Some(data))?;
        result["owner"].as_bool().ok_or_else(|| anyhow!(INVALID))
    }

    pub fn get<T: DeserializeOwned>(&self, creds: &Credentials, path: &str) -> Result<T> {
        self.send(Method::GET, path, Some(creds), None)
    }

    pub fn post<T: DeserializeOwned>(
        &self,
        creds: &Credentials,
        path: &str,
        body: &Value,
    ) -> Result<T> {
        self.send(Method::POST, path, Some(creds), Some(body))
    }

    pub fn delete(&self, creds: &Credentials, path: &str) -> Result<()> {
        self.send::<Value>(Method::DELETE, path, Some(creds), None)?;
        Ok(())
    }

    fn send<T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        creds: Option<&Credentials>,
        body: Option<&Value>,
    ) -> Result<T> {
        let mut request = self.client.request(method, format!("{}{path}", self.base));
        if let Some(credentials) = creds {
            request = request.bearer_auth(credentials.token().as_str());
        }
        if let Some(data) = body {
            request = request.json(data);
        }
        let response = request.send().map_err(|_| anyhow!(OFFLINE))?;
        let status = response.status();
        if !status.is_success() {
            let message=match status {
                StatusCode::UNAUTHORIZED => "This computer no longer has access. Forget the connection here and get a new invitation.",
                StatusCode::FORBIDDEN if creds.is_none() => "This invitation is invalid, expired or already used. Ask for a new one.",
                StatusCode::FORBIDDEN => "Only a workspace owner can do that.",
                StatusCode::NOT_FOUND => "That item is no longer available. Refresh private sync.",
                StatusCode::CONFLICT if path=="invites" => "Cancel the existing recovery file or an unused invitation before saving a new one.",
                StatusCode::CONFLICT if path.starts_with("devices/") => "Keep at least one owner connected. Use a recovery file to add another owner first.",
                StatusCode::CONFLICT => "The shared version or access list changed. Refresh and review it again.",
                StatusCode::PAYLOAD_TOO_LARGE | StatusCode::INSUFFICIENT_STORAGE => "This version exceeds the workspace limit. Select fewer files or contact the owner.",
                StatusCode::TOO_MANY_REQUESTS => "Too many requests. Wait a minute and try again.",
                _ => "The service couldn’t complete the request. Refresh private sync and try again.",
            };
            bail!("{message}");
        }
        let mut bytes = Vec::new();
        response
            .take(LIMIT + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| anyhow!(OFFLINE))?;
        ensure!(bytes.len() as u64 <= LIMIT, "{INVALID}");
        serde_json::from_slice(&bytes).map_err(|_| anyhow!(INVALID))
    }
}
