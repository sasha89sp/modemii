use crate::updater::is_tag_prerelease;
use serde::Deserialize;
use std::path::Path;

#[derive(Debug, Deserialize)]
pub struct GhAsset {
    pub name: String,
    pub browser_download_url: String,
    pub size: u64,
}

#[derive(Debug, Deserialize)]
pub struct GhRelease {
    pub tag_name: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub body: Option<String>,
    pub html_url: String,
    #[serde(default)]
    pub draft: bool,
    #[serde(default)]
    pub prerelease: bool,
    #[serde(default)]
    pub assets: Vec<GhAsset>,
}

pub struct NormalizedRelease {
    pub tag: String,
    pub title: String,
    pub html_url: String,
    pub notes: String,
    pub prerelease: bool,
    pub assets: Vec<GhAsset>,
}

pub fn asset_priority(name: &str) -> u8 {
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".txt")
        || lower.ends_with(".sig")
        || lower.ends_with(".sha256")
        || lower.ends_with(".blockmap")
        || lower.contains("checksums")
        || lower.contains("sha256sums")
    {
        return 0;
    }

    #[cfg(target_os = "windows")]
    {
        let is_installer =
            lower.contains("setup") || lower.contains("nsis") || lower.ends_with(".msi");
        if lower.ends_with(".exe") && !is_installer {
            return 100;
        }
        if lower.ends_with(".zip")
            && (lower.contains("win") || lower.contains("x64") || lower.contains("portable"))
        {
            return 90;
        }
        if lower.ends_with(".exe") {
            return 75;
        }
        if lower.ends_with(".zip") {
            return 60;
        }
        return 0;
    }
    #[cfg(target_os = "android")]
    {
        if lower.ends_with(".apk") {
            return 100;
        }
        return 0;
    }
    #[cfg(target_os = "macos")]
    {
        if lower.ends_with(".dmg") {
            return 100;
        }
        if lower.ends_with(".app.tar.gz") || lower.ends_with(".zip") {
            return 80;
        }
        return 0;
    }
    #[cfg(all(
        not(target_os = "windows"),
        not(target_os = "android"),
        not(target_os = "macos")
    ))]
    {
        if lower.ends_with(".appimage") {
            return 100;
        }
        if lower.ends_with(".deb") {
            return 85;
        }
        if lower.ends_with(".tar.gz") {
            return 70;
        }
        0
    }
}

pub fn pick_best_assets(assets: &[GhAsset]) -> (Option<&GhAsset>, Option<String>) {
    let best = assets
        .iter()
        .filter_map(|a| {
            let p = asset_priority(&a.name);
            if p > 0 { Some((p, a)) } else { None }
        })
        .max_by_key(|(p, _)| *p)
        .map(|(_, a)| a);

    let checksums = assets
        .iter()
        .find(|a| {
            let l = a.name.to_ascii_lowercase();
            l == "checksums.txt" || l == "sha256sums-tauri.txt" || l.contains("checksum")
        })
        .map(|a| a.browser_download_url.clone());

    (best, checksums)
}

fn extract_xml_tag(block: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}");
    let start_tag = block.find(&open)?;
    let after_gt = block[start_tag..].find('>')? + start_tag + 1;
    let close = format!("</{tag}>");
    let end = block[after_gt..].find(&close)? + after_gt;
    Some(block[after_gt..end].trim().to_string())
}

fn extract_atom_link_href(block: &str) -> Option<String> {
    let pos = block.find("<link")?;
    let end = block[pos..].find('>')? + pos;
    let tag = &block[pos..=end];
    let href_pos = tag.find("href=\"")?;
    let rest = &tag[href_pos + 6..];
    let q_end = rest.find('"')?;
    Some(rest[..q_end].to_string())
}

fn decode_xml_entities(input: &str) -> String {
    input
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
}

fn strip_html_tags(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut in_tag = false;
    for ch in raw.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn parse_atom_releases(xml: &str) -> Vec<NormalizedRelease> {
    let mut list = Vec::new();
    let mut cursor = 0usize;
    while let Some(rel_start) = xml[cursor..].find("<entry>") {
        let abs_start = cursor + rel_start;
        let Some(rel_end) = xml[abs_start..].find("</entry>") else {
            break;
        };
        let block = &xml[abs_start..abs_start + rel_end];
        cursor = abs_start + rel_end + 8;

        let link = extract_atom_link_href(block).unwrap_or_default();
        let tag_from_link = link
            .rsplit('/')
            .next()
            .map(str::trim)
            .unwrap_or("")
            .to_string();
        let title = decode_xml_entities(&extract_xml_tag(block, "title").unwrap_or_default());
        let tag = if !tag_from_link.is_empty() {
            tag_from_link
        } else {
            title.clone()
        };
        if tag.is_empty() {
            continue;
        }
        let raw_content = extract_xml_tag(block, "content").unwrap_or_default();
        let notes = strip_html_tags(&decode_xml_entities(&raw_content));
        list.push(NormalizedRelease {
            prerelease: is_tag_prerelease(&tag, false),
            tag,
            title,
            html_url: link,
            notes,
            assets: Vec::new(),
        });
    }
    list
}

pub fn parse_expanded_assets_html(repo: &str, html: &str) -> Vec<GhAsset> {
    let needle = format!("/{repo}/releases/download/");
    let mut out = Vec::new();
    let mut idx = 0usize;
    while let Some(pos) = html[idx..].find(&needle) {
        let abs = idx + pos;
        let rest = &html[abs..];
        let Some(q) = rest.find('"') else {
            break;
        };
        let rel_path = &rest[..q];
        idx = abs + q + 1;
        let name = rel_path.rsplit('/').next().unwrap_or("").to_string();
        if name.is_empty() || out.iter().any(|a: &GhAsset| a.name == name) {
            continue;
        }
        out.push(GhAsset {
            name,
            browser_download_url: format!("https://github.com{rel_path}"),
            size: 0,
        });
    }
    out
}

pub fn parse_checksum_for_asset(text: &str, asset_name: &str) -> Option<String> {
    let target = asset_name.to_ascii_lowercase();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let Some(hash) = parts.next() else {
            continue;
        };
        let Some(file_part) = parts.next() else {
            continue;
        };
        let clean_file = file_part.trim_start_matches('*');
        let base = Path::new(clean_file)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(clean_file)
            .to_ascii_lowercase();
        if base == target && hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit()) {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}
