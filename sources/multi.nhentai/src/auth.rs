use crate::{USER_AGENT, settings};
use aidoku::{
	Result,
	alloc::string::ToString,
	imports::{error::AidokuError, net::Request, std::sleep},
	prelude::*,
};
use serde::de::DeserializeOwned;

const MAX_RETRIES: u8 = 1;
const MAX_AUTOMATIC_BACKOFF_SECONDS: i32 = 30;

fn request_get_with_auth(url: &str, api_key: Option<&str>) -> Result<Request> {
	if !url.starts_with("https://nhentai.net/api/v2/") {
		bail!("Refusing to send nhentai API credentials outside the API host")
	}
	let mut request = Request::get(url)?.header("User-Agent", USER_AGENT);
	if let Some(api_key) = api_key {
		request = request.header("Authorization", &format!("Key {api_key}"));
	}
	Ok(request)
}

/// Fetches and parses JSON. Logs only endpoint category, status, and response classification;
/// never logs URLs, titles, response bodies, or API key values.
pub fn get_json<T: DeserializeOwned>(url: &str, endpoint: &str) -> Result<T> {
	get_json_with_auth(url, endpoint, settings::get_api_key().as_deref())
}

fn get_json_with_auth<T: DeserializeOwned>(
	url: &str,
	endpoint: &str,
	api_key: Option<&str>,
) -> Result<T> {
	let mut retries = 0;
	loop {
		let response = match request_get_with_auth(url, api_key)?.send() {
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
			Err(AidokuError::JsonParseError(json_error)) => {
				let classification = if json_error.as_ref().to_string().contains("missing field") {
					"json_missing_field"
				} else {
					"json_decode_or_schema_error"
				};
				println!(
					"[nhentai] endpoint={endpoint} status={status} response_type={response_type} classification={classification}"
				);
				bail!("nhentai returned JSON that does not match the expected API response")
			}
			Err(_) => {
				println!(
					"[nhentai] endpoint={endpoint} status={status} response_type={response_type} classification=response_read_error"
				);
				bail!("nhentai API response could not be read")
			}
		};
	}
}

