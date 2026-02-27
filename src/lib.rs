#![no_std]
use aidoku::{
    Chapter, DeepLinkHandler, DeepLinkResult, FilterValue, Home, HomeComponent, HomeComponentValue,
    HomeLayout, Listing, ListingProvider, Manga, MangaPageResult, MangaStatus,
    Page, PageContent, Result, Source,
    alloc::{String, Vec, string::ToString, vec, format},
    imports::{
        html::{Element, Document},
        net::{Request, TimeUnit, set_rate_limit},
    },
    prelude::*,
};

const BASE_URL: &str = "https://violetscans.org";

struct EnVioletScans;

fn parse_manga_list(html: Document) -> Result<MangaPageResult> {
    let mut entries = Vec::new();
    let has_next_page = html.select_first("a.next").is_some();

    for item in html.select(".bsx").into_iter().flatten() {
        let a = item.select_first("a");
        if let Some(a_node) = a {
            let url = a_node.attr("href").unwrap_or_default();
            let mut title = a_node.attr("title").unwrap_or_default();
            if title.is_empty() {
                title = item.select_first(".tt").and_then(|n: Element| n.text()).unwrap_or_default().trim().to_string();
            }
            
            let mut cover = item.select_first("img").and_then(|n: Element| n.attr("src")).unwrap_or_default();
            if cover.is_empty() {
                cover = item.select_first("img").and_then(|n: Element| n.attr("data-src")).unwrap_or_default();
            }

            if !url.is_empty() {
                let key = url.replace(BASE_URL, "").replace("/comics/", "").replace("/manga/", "").replace("/", "");
                entries.push(Manga {
                    key,
                    cover: Some(cover),
                    title,
                    url: Some(url),
                    ..Default::default()
                });
            }
        }
    }

    Ok(MangaPageResult { entries, has_next_page })
}

impl Source for EnVioletScans {
    fn new() -> Self {
        set_rate_limit(10, 1, TimeUnit::Seconds);
        Self
    }

    fn get_search_manga_list(
        &self,
        query: Option<String>,
        page: i32,
        _filters: Vec<FilterValue>,
    ) -> Result<MangaPageResult> {
        if let Some(q) = query {
            let url = format!("{}/?s={}", BASE_URL, q);
            let html = Request::get(&url)?.html()?;
            parse_manga_list(html)
        } else {
            let url = format!("{}/comics/?page={}&order=update", BASE_URL, page);
            let html = Request::get(&url)?.html()?;
            parse_manga_list(html)
        }
    }

    fn get_manga_update(
        &self,
        mut manga: Manga,
        needs_details: bool,
        needs_chapters: bool,
    ) -> Result<Manga> {
        let url = format!("{}/comics/{}/", BASE_URL, manga.key);
        
        if needs_details {
            let html = Request::get(&url)?.html()?;
            manga.title = html.select_first("h1.entry-title").and_then(|e: Element| e.text()).unwrap_or(manga.title);
            manga.cover = html.select_first(".thumb img").and_then(|e: Element| e.attr("src")).or(manga.cover);
            manga.description = html.select_first(".entry-content p").and_then(|e: Element| e.text());
            manga.url = Some(url.clone());
            manga.viewer = aidoku::Viewer::Webtoon;
            
            for item in html.select(".imptdt").into_iter().flatten() {
                let text = item.text().unwrap_or_default();
                if text.contains("Author") {
                    if let Some(author) = item.select_first("i").and_then(|e: Element| e.text()) {
                        manga.authors = Some(vec![author]);
                    }
                } else if text.contains("Status") {
                    if let Some(s) = item.select_first("i").and_then(|e: Element| e.text()) {
                        let s_lower = s.to_lowercase();
                        manga.status = if s_lower.contains("ongoing") {
                            MangaStatus::Ongoing
                        } else if s_lower.contains("completed") {
                            MangaStatus::Completed
                        } else if s_lower.contains("hiatus") {
                            MangaStatus::Hiatus
                        } else if s_lower.contains("cancelled") || s_lower.contains("dropped") {
                            MangaStatus::Cancelled
                        } else {
                            MangaStatus::Unknown
                        };
                    }
                }
            }
            
            let mut tags = Vec::new();
            for genre in html.select(".mgen a").into_iter().flatten() {
                if let Some(g) = genre.text() {
                    tags.push(g);
                }
            }
            if !tags.is_empty() {
                manga.tags = Some(tags);
            }
        }

        if needs_chapters {
            let html = Request::get(&url)?.html()?;
            let mut chapters = Vec::new();
            let mut chapter_num = html.select(".chbox").into_iter().flatten().count() as f32;
            
            for item in html.select(".chbox").into_iter().flatten() {
                let mut chapter_url = "".to_string();
                if let Some(parent) = item.parent() {
                    if let Some(a_tag) = parent.select_first("a") {
                        chapter_url = a_tag.attr("href").unwrap_or_default();
                    }
                }
                
                if chapter_url.is_empty() {
                    if let Some(a_tag) = item.select_first("a") {
                        chapter_url = a_tag.attr("href").unwrap_or_default();
                    }
                }
                
                let key = chapter_url.replace(BASE_URL, "").replace("/", "");
                let title = item.select_first(".chapternum").and_then(|e: Element| e.text());
                
                chapters.push(Chapter {
                    key,
                    title,
                    url: Some(chapter_url),
                    chapter_number: Some(chapter_num),
                    ..Default::default()
                });
                chapter_num -= 1.0;
            }
            manga.chapters = Some(chapters);
        }

        Ok(manga)
    }

    fn get_page_list(&self, _manga: Manga, chapter: Chapter) -> Result<Vec<Page>> {
        let url = format!("{}/{}/", BASE_URL, chapter.key);
        let html_str = Request::get(&url)?.string()?;
        
        let mut pages = Vec::new();
        
        let marker = r#""images":["#;
        if let Some(start_idx) = html_str.find(marker) {
            let array_start = start_idx + marker.len();
            if let Some(array_end) = html_str[array_start..].find("]") {
                let json_array = &html_str[array_start..array_start + array_end];
                for s in json_array.split(',') {
                    let clean = s.trim().replace("\\\"", "").replace("\"", "").replace("\\", "");
                    if clean.is_empty() { continue; }
                    pages.push(Page {
                        content: PageContent::url(clean),
                        ..Default::default()
                    });
                }
            }
        }
        
        Ok(pages)
    }
}

impl ListingProvider for EnVioletScans {
    fn get_manga_list(&self, listing: Listing, page: i32) -> Result<MangaPageResult> {
        let order = match listing.name.as_str() {
            "Latest Update" => "update",
            "Latest Updates" => "update",
            "Editor's Choice" => "popular",
            "Trending Daily" => "popular",
            "Trending Weekly" => "popular",
            "Trending All Time" => "popular",
            _ => "update",
        };
        let url = format!("{}/comics/?page={}&order={}", BASE_URL, page, order);
        let html = Request::get(&url)?.html()?;
        parse_manga_list(html)
    }
}

impl Home for EnVioletScans {
    fn get_home(&self) -> Result<HomeLayout> {
        let mut components = Vec::new();
        
        let url = format!("{}/", BASE_URL);
        let html = Request::get(&url)?.html()?;
        
        // 1. Featured (Slider)
        let mut featured_links = Vec::new();
        for item in html.select(".slidernew .swiper-slide").into_iter().flatten() {
            if let Some(a) = item.select_first("a") {
                let url = a.attr("href").unwrap_or_default();
                if let Some(img) = a.select_first("img") {
                    let cover = img.attr("src").unwrap_or_default();
                    let title = img.attr("alt").unwrap_or_default();
                    if !url.is_empty() {
                        let key = url.replace(BASE_URL, "").replace("/comics/", "").replace("/manga/", "").replace("/", "");
                        let manga = Manga {
                            key: key.clone(),
                            cover: Some(cover.clone()),
                            title: title.clone(),
                            url: Some(url.clone()),
                            ..Default::default()
                        };
                        featured_links.push(aidoku::Link {
                            title,
                            subtitle: None,
                            image_url: Some(cover),
                            value: Some(aidoku::LinkValue::Manga(manga)),
                        });
                    }
                }
            }
        }
        if !featured_links.is_empty() {
            components.push(HomeComponent {
                title: Some("Featured".to_string()),
                subtitle: None,
                value: HomeComponentValue::ImageScroller {
                    links: featured_links,
                    auto_scroll_interval: Some(6.0),
                    width: None,
                    height: None,
                },
            });
        }

        // Parse bixbox sections (Popular Today, New Series, Latest Update)
        for bixbox in html.select(".bixbox").into_iter().flatten() {
            if let Some(h2) = bixbox.select_first("h2").and_then(|e: Element| e.text()) {
                let mut entries = Vec::new();
                for item in bixbox.select(".bsx").into_iter().flatten() {
                    if let Some(a) = item.select_first("a") {
                        let url = a.attr("href").unwrap_or_default();
                        let mut title = a.attr("title").unwrap_or_default();
                        if title.is_empty() {
                            title = item.select_first(".tt").and_then(|e: Element| e.text()).unwrap_or_default().trim().to_string();
                        }
                        
                        let mut cover = "".to_string();
                        if let Some(img) = item.select_first("img") {
                            cover = img.attr("src").unwrap_or_default();
                            if cover.is_empty() {
                                cover = img.attr("data-src").unwrap_or_default();
                            }
                        }

                        if !url.is_empty() {
                            let key = url.replace(BASE_URL, "").replace("/comics/", "").replace("/manga/", "").replace("/", "");
                            entries.push(Manga {
                                key,
                                cover: Some(cover),
                                title,
                                url: Some(url),
                                ..Default::default()
                            });
                        }
                    }
                }
                
                if !entries.is_empty() {
                    let listing = Listing {
                        id: h2.replace(" ", ""),
                        name: h2.clone(),
                        ..Default::default()
                    };
                    
                    let value = if h2.contains("Latest Update") {
                        HomeComponentValue::MangaList {
                            ranking: false,
                            page_size: Some(20),
                            entries: entries.into_iter().map(Into::into).collect(),
                            listing: Some(listing),
                        }
                    } else {
                        HomeComponentValue::Scroller {
                            entries: entries.into_iter().map(Into::into).collect(),
                            listing: Some(listing),
                        }
                    };
                    
                    components.push(HomeComponent {
                        title: Some(h2.clone()),
                        subtitle: None,
                        value,
                    });
                }
            }
        }

        Ok(HomeLayout { components })
    }
}

impl DeepLinkHandler for EnVioletScans {
    fn handle_deep_link(&self, _url: String) -> Result<Option<DeepLinkResult>> {
        Ok(None)
    }
}

register_source!(EnVioletScans, ListingProvider, Home, DeepLinkHandler);