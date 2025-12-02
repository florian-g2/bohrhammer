use crate::api_client::{ApiClientTrait, FetchResponseRaw};
use anyhow::{bail, Error};
use headless_chrome::{Browser, LaunchOptions, Tab};
use std::ffi::OsString;
use std::sync::Arc;
use std::time::Duration;
use ureq::http::Method;

pub struct BrowserClient {
    _browser: Browser,
    tab: Arc<Tab>,
}

impl BrowserClient {
    pub fn new() -> Result<Self, Error> {
        let mut options = LaunchOptions::default();
        options.headless = true;
        options.idle_browser_timeout = Duration::from_hours(30 * 24);
        options.enable_gpu = true;
        
        let user_agent = OsString::from("--user-agent=Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/142.0.0.0 Safari/537.36 Edg/142.0.0.0");
        options.args.push(&user_agent);

        let browser = Browser::new(options)?;

        let tab = browser.new_tab()?;
        
        tab.navigate_to("https://sm.midnight.gd")?;
        tab.wait_until_navigated()?;

        Ok(BrowserClient {
            _browser: browser,
            tab
        })
    }
}

impl ApiClientTrait for BrowserClient {
    fn send_request(&mut self, path: &str, method: Method) -> Result<FetchResponseRaw, Error> {
        let url = format!("https://sm.midnight.gd/api{}", path);
        let javascript = format!(r#"
            (async () => {{
                try {{
                    const response = await fetch('{}', {{
                        method: '{}'
                    }});
                    const text = await response.text();
                    return JSON.stringify({{
                        status: response.status,
                        body: text
                    }});
                }} catch (e) {{
                    return JSON.stringify({{
                        status: 0,
                        body: ''
                    }});
                }}
            }})();
        "#, url, method.as_str());

        let result = self.tab.evaluate(&javascript, true)?;

        let return_value_str = match result.value {
            Some(serde_json::Value::String(return_value_str)) => return_value_str,
            Some(other) => bail!("Unexpected response type from fetch: {:?}", other),
            None => bail!("Failed to get fetch response: None"),
        };

        let fetch_response_raw = serde_json::from_str::<FetchResponseRaw>(&return_value_str)?;
        Ok(fetch_response_raw)
    }
}