use crate::{API_URL, NHentai, auth, models::NHentaiSearchResponse, settings};
use aidoku::{
	Home, HomeComponent, HomeLayout, HomePartialResult, Listing, ListingKind, Manga, Result,
	alloc::{Vec, vec},
	helpers::uri::encode_uri_component,
	imports::std::send_partial_result,
	prelude::*,
};

fn send_component(component: HomeComponent) {
	send_partial_result(&HomePartialResult::Component(component));
}

impl Home for NHentai {
	fn get_home(&self) -> Result<HomeLayout> {
		// send basic home layout
		send_partial_result(&HomePartialResult::Layout(HomeLayout {
			components: vec![
				HomeComponent {
					title: Some("Popular Today".into()),
					subtitle: None,
					value: aidoku::HomeComponentValue::empty_big_scroller(),
				},
				HomeComponent {
					title: Some("Popular This Week".into()),
					subtitle: None,
					value: aidoku::HomeComponentValue::empty_manga_list(),
				},
				HomeComponent {
					title: Some("Popular All Time".into()),
					subtitle: None,
					value: aidoku::HomeComponentValue::empty_manga_list(),
				},
				HomeComponent {
					title: Some("Latest".into()),
					subtitle: None,
					value: aidoku::HomeComponentValue::empty_scroller(),
				},
			],
		}));

		let blocklist = settings::get_blocklist();
		let mut query_parts = Vec::new();

		if let Some(language) = settings::get_language() {
			query_parts.push(format!("language:{language}"));
		}
		for blocked in blocklist.iter() {
			if !blocked.is_empty() {
				query_parts.push(format!("-tag:\"{blocked}\""));
			}
		}

		let query = encode_uri_component(if query_parts.is_empty() {
			" ".into()
		} else {
			query_parts.join(" ")
		});

		let popular_today = auth::get_json::<NHentaiSearchResponse>(
			&format!("{API_URL}/search?query={query}&page=1&sort=popular-today"),
			"home_popular_today",
		)?
		.result
		.into_iter()
		.map(|gallery| gallery.into())
		.collect::<Vec<Manga>>();
		let popular_week = auth::get_json::<NHentaiSearchResponse>(
			&format!("{API_URL}/search?query={query}&page=1&sort=popular-week"),
			"home_popular_week",
		)?
		.result
		.into_iter()
		.map(|gallery| gallery.into())
		.collect::<Vec<Manga>>();
		let popular_all = auth::get_json::<NHentaiSearchResponse>(
			&format!("{API_URL}/search?query={query}&page=1&sort=popular"),
			"home_popular_all",
		)?
		.result
		.into_iter()
		.map(|gallery| gallery.into())
		.collect::<Vec<Manga>>();
		let recent = auth::get_json::<NHentaiSearchResponse>(
			&format!("{API_URL}/search?query={query}&page=1&sort=date"),
			"home_latest",
		)?
		.result
		.into_iter()
		.map(|gallery| gallery.into())
		.collect::<Vec<Manga>>();

		if !popular_today.is_empty() {
			send_component(HomeComponent {
				title: Some("Popular Today".into()),
				subtitle: None,
				value: aidoku::HomeComponentValue::BigScroller {
					entries: popular_today,
					auto_scroll_interval: Some(8.0),
				},
			});
		}

		if !popular_week.is_empty() {
			send_component(HomeComponent {
				title: Some("Popular This Week".into()),
				subtitle: None,
				value: aidoku::HomeComponentValue::MangaList {
					ranking: true,
					page_size: Some(3),
					entries: popular_week.into_iter().map(|item| item.into()).collect(),
					listing: Some(Listing {
						id: "popular-week".into(),
						name: "Popular This Week".into(),
						kind: if settings::get_list_viewer() {
							ListingKind::List
						} else {
							ListingKind::Default
						},
					}),
				},
			});
		}

		if !popular_all.is_empty() {
			send_component(HomeComponent {
				title: Some("Popular All Time".into()),
				subtitle: None,
				value: aidoku::HomeComponentValue::MangaList {
					ranking: true,
					page_size: Some(3),
					entries: popular_all.into_iter().map(|item| item.into()).collect(),
					listing: Some(Listing {
						id: "popular".into(),
						name: "Popular All Time".into(),
						kind: if settings::get_list_viewer() {
							ListingKind::List
						} else {
							ListingKind::Default
						},
					}),
				},
			});
		}

		if !recent.is_empty() {
			send_component(HomeComponent {
				title: Some("Latest".into()),
				subtitle: None,
				value: aidoku::HomeComponentValue::Scroller {
					entries: recent.into_iter().map(|item| item.into()).collect(),
					listing: Some(Listing {
						id: "latest".into(),
						name: "Latest".into(),
						kind: if settings::get_list_viewer() {
							ListingKind::List
						} else {
							ListingKind::Default
						},
					}),
				},
			});
		}

		Ok(HomeLayout::default())
	}
}
