use crate::{API_URL, NHentaiSearchResponse, USER_AGENT};
use aidoku::{
	HashMap, Result,
	alloc::{String, Vec, string::ToString},
	imports::{
		defaults::{DefaultValue, defaults_get, defaults_set},
		net::Request,
		std::{current_date, sleep},
	},
	prelude::*,
};
use serde::de::DeserializeOwned;

const COOKIE_KEY: &str = "auth_cookie";
const CAPTURED_AT_KEY: &str = "auth_captured_at";
const LOGIN_WINDOW: i64 = 60;
const MAX_RETRIES: u8 = 1;
const MAX_AUTOMATIC_BACKOFF_SECONDS: i32 = 30;

/// Returns the Cookie header captured from the nhentai web login page.
pub fn cookie_header() -> Option<String> {
	defaults_get::<String>(COOKIE_KEY).filter(|value| !value.is_empty())
}

/// Builds a stable Cookie header from the cookies supplied for the nhentai login page.
fn cookie_header_from_map(cookies: &HashMap<String, String>) -> Option<String> {
	let mut pairs: Vec<String> = cookies
		.iter()
		.filter(|(_, value)| !value.is_empty())
		.map(|(name, value)| format!("{name}={value}"))
		.collect();
	pairs.sort();
	(!pairs.is_empty()).then(|| pairs.join("; "))
}

fn request_get_with_cookie(url: &str, cookie: Option<&str>) -> Result<Request> {
	if !url.starts_with("https://nhentai.net/api/v2/") {
		bail!("Refusing to send nhentai session cookies outside the API host")
	}
	let mut request = Request::get(url)?.header("User-Agent", USER_AGENT);
	if let Some(cookie) = cookie {
		request = request.header("Cookie", cookie);
	}
	Ok(request)
}

/// Fetches and parses JSON. Logs only endpoint category, status, and response classification;
/// never logs URLs, titles, response bodies, or Cookie values.
pub fn get_json<T: DeserializeOwned>(url: &str, endpoint: &str) -> Result<T> {
	get_json_with_cookie(url, endpoint, cookie_header().as_deref())
}

fn get_json_with_cookie<T: DeserializeOwned>(
	url: &str,
	endpoint: &str,
	cookie: Option<&str>,
) -> Result<T> {
	let mut retries = 0;
	loop {
		let response = match request_get_with_cookie(url, cookie)?.send() {
			Ok(response) => response,
			Err(_) => {
				println!("[nhentai] endpoint={endpoint} classification=transport_error");
				bail!("nhentai API transport request failed")
			}
		};
		let status = response.status_code();
		let content_type = response
			.get_header("Content-Type")
			.unwrap_or_default()
			.to_lowercase();
		let is_html = content_type.contains("text/html");
		let response_type = if is_html {
			"html"
		} else if content_type.contains("json") {
			"json"
		} else {
			"other"
		};
		let is_cf_challenge = response
			.get_header("cf-mitigated")
			.is_some_and(|value| value.eq_ignore_ascii_case("challenge"));

		if status == 429 && retries < MAX_RETRIES {
			let wait_seconds = match response.get_header("Retry-After") {
				Some(value) => value.parse::<i32>().ok(),
				None => Some(2),
			};
			if let Some(wait_seconds) = wait_seconds
				&& wait_seconds > 0
				&& wait_seconds <= MAX_AUTOMATIC_BACKOFF_SECONDS
			{
				println!(
					"[nhentai] endpoint={endpoint} status=429 classification=rate_limited retry_seconds={wait_seconds}"
				);
				sleep(wait_seconds);
				retries += 1;
				continue;
			}
		}

		if !(200..300).contains(&status) {
			let classification = if status == 429 {
				"rate_limited"
			} else if is_cf_challenge || (status == 403 && is_html) {
				"challenge_or_html_block"
			} else {
				"http_error"
			};
			println!(
				"[nhentai] endpoint={endpoint} status={status} response_type={response_type} classification={classification}"
			);
			if status == 429 {
				bail!("nhentai rate limited this request (HTTP 429); wait and try again")
			}
			if classification == "challenge_or_html_block" {
				bail!("nhentai returned an access challenge instead of API data (HTTP {status})")
			}
			bail!("nhentai API returned HTTP {status}")
		}

		if is_cf_challenge || is_html {
			println!(
				"[nhentai] endpoint={endpoint} status={status} response_type={response_type} classification=html_or_challenge"
			);
			bail!("nhentai returned an HTML challenge instead of API JSON")
		}

		return match response.get_json_owned::<T>() {
			Ok(value) => Ok(value),
			Err(error) => {
				let error_text = error.to_string();
				let classification = if error_text.contains("missing field") {
					"json_missing_field"
				} else {
					"json_decode_or_schema_error"
				};
				println!(
					"[nhentai] endpoint={endpoint} status={status} response_type={response_type} classification={classification}"
				);
				bail!("nhentai returned JSON that does not match the expected API response")
			}
		};
	}
}

/// Captures a web session and probes the public API for diagnostics.
/// The API probe cannot establish account identity; captured cookies may still
/// help with challenges even when the probe is currently blocked.
pub fn capture_web_login(cookies: HashMap<String, String>) -> Result<bool> {
	let Some(header) = cookie_header_from_map(&cookies) else {
		return Ok(false);
	};

	let probe_url = format!("{API_URL}/search?query=%20&page=1&sort=date");
	let probe_succeeded = get_json_with_cookie::<NHentaiSearchResponse>(
		&probe_url,
		"session_probe",
		Some(&header),
	)
	.is_ok();

	defaults_set(COOKIE_KEY, DefaultValue::String(header));
	defaults_set(
		CAPTURED_AT_KEY,
		DefaultValue::String(current_date().to_string()),
	);
	println!(
		"[nhentai] endpoint=session_probe classification={}",
		if probe_succeeded {
			"api_json_reachable"
		} else {
			"session_captured_api_unverified"
		}
	);
	Ok(true)
}

/// Aidoku sends the same notification for login and logout. A recent capture
/// identifies the login notification; an older/no capture means the user logged out.
pub fn handle_login_notification() {
	let captured_at = defaults_get::<String>(CAPTURED_AT_KEY)
		.and_then(|value| value.parse::<i64>().ok())
		.unwrap_or(0);
	if current_date() - captured_at < LOGIN_WINDOW {
		defaults_set(CAPTURED_AT_KEY, DefaultValue::Null);
		return;
	}
	clear();
}

fn clear() {
	defaults_set(COOKIE_KEY, DefaultValue::Null);
	defaults_set(CAPTURED_AT_KEY, DefaultValue::Null);
}
