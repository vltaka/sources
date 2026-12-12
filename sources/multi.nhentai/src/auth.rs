use crate::{API_URL, NHentaiSearchResponse, USER_AGENT};
use aidoku::{
	HashMap, Result,
	alloc::{String, Vec, string::ToString},
	imports::{
		defaults::{DefaultValue, defaults_get, defaults_set},
		net::Request,
		std::current_date,
	},
	prelude::*,
};

const COOKIE_KEY: &str = "auth_cookie";
const CAPTURED_AT_KEY: &str = "auth_captured_at";
const LOGIN_WINDOW: i64 = 60;

/// Returns the Cookie header captured from the nhentai web login page.
pub fn cookie_header() -> Option<String> {
	defaults_get::<String>(COOKIE_KEY).filter(|value| !value.is_empty())
}

/// Builds a stable Cookie header without exposing cookies to image CDNs.
fn cookie_header_from_map(cookies: &HashMap<String, String>) -> Option<String> {
	let mut pairs: Vec<String> = cookies
		.iter()
		.filter(|(_, value)| !value.is_empty())
		.map(|(name, value)| format!("{name}={value}"))
		.collect();
	pairs.sort();
	(!pairs.is_empty()).then(|| pairs.join("; "))
}

/// Creates an API request with the stored nhentai session, if one exists.
pub fn request_get(url: &str) -> Result<Request> {
	let mut request = Request::get(url)?.header("User-Agent", USER_AGENT);
	if let Some(cookie) = cookie_header() {
		request = request.header("Cookie", &cookie);
	}
	Ok(request)
}

/// Accepts a web login only when the captured session can reach and decode the API.
/// This confirms API-session usability, not an account identity.
pub fn capture_web_login(cookies: HashMap<String, String>) -> Result<bool> {
	let Some(header) = cookie_header_from_map(&cookies) else {
		return Ok(false);
	};

	let probe_url = format!("{API_URL}/search?query=%20&page=1&sort=date");
	let response = match Request::get(&probe_url)?
		.header("User-Agent", USER_AGENT)
		.header("Cookie", &header)
		.send()
	{
		Ok(response) => response,
		Err(_) => return Ok(false),
	};

	if !(200..300).contains(&response.status_code())
		|| response.get_json::<NHentaiSearchResponse>().is_err()
	{
		return Ok(false);
	}

	defaults_set(COOKIE_KEY, DefaultValue::String(header));
	defaults_set(
		CAPTURED_AT_KEY,
		DefaultValue::String(current_date().to_string()),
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
