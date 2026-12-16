//! Reading the posts of an Instagram data export ("Download your
//! information", JSON format).
//!
//! The export lists posts in `posts_1.json`, `posts_2.json` … (older exports:
//! `content/posts_1.json`, newer ones: `your_instagram_activity/content/`,
//! sometimes wrapped in an object). Each post has a list of media with a
//! `uri` relative to the export root, a `creation_timestamp` and its caption
//! as `title`, either on the post or, for single photos, on the medium.
//! Reels (`reels.json`) are read too: their caption may be a recipe even
//! though the video itself is skipped.
//!
//! Instagram writes the UTF-8 bytes of every non-ASCII character as separate
//! `\u00XX` escapes, so "ö" arrives as "Ã¶"; [`fix_mojibake`] undoes that.

use serde_json::Value;

use crate::util::sha256_hex;

/// One post, as read from the export.
#[derive(Debug, Clone, PartialEq)]
pub struct Post {
    /// Stable identity across repeated imports (see [`source_key`]).
    pub key: String,
    pub caption: String,
    pub posted_at: Option<i64>,
    /// Photo paths relative to the export root, in carousel order.
    pub images: Vec<String>,
    /// Number of videos (skipped).
    pub videos: usize,
    /// Media with an unknown file type (skipped).
    pub other: usize,
}

/// Is this file (by its path in the export) a list of posts?
pub fn is_posts_file(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path).to_ascii_lowercase();
    let Some(stem) = name.strip_suffix(".json") else {
        return false;
    };
    // posts.json, posts_1.json, reels.json; not posts_viewed.json and the like.
    let numbered = |prefix: &str| {
        stem == prefix
            || stem
                .strip_prefix(prefix)
                .and_then(|r| r.strip_prefix('_'))
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    };
    numbered("posts") || numbered("reels")
}

/// Undo Instagram's double encoding: a string whose characters all fit in a
/// byte and whose bytes form valid UTF-8 is decoded as UTF-8. Anything else
/// (already correct text, emojis that were escaped properly) stays as it is.
pub fn fix_mojibake(s: &str) -> String {
    if s.is_ascii() || s.chars().any(|c| c as u32 > 0xFF) {
        return s.to_string();
    }
    let bytes: Vec<u8> = s.chars().map(|c| c as u32 as u8).collect();
    match String::from_utf8(bytes) {
        Ok(fixed) => fixed,
        Err(_) => s.to_string(),
    }
}

/// Identity of a post: Instagram exports carry no post id, so it is a hash
/// of the creation time and the media paths, which stay the same in a later
/// export of the same account.
pub fn source_key(posted_at: Option<i64>, uris: &[String]) -> String {
    let mut s = posted_at.map(|t| t.to_string()).unwrap_or_default();
    for u in uris {
        s.push('\n');
        s.push_str(u);
    }
    format!("ig:{}", &sha256_hex(&s)[..24])
}

enum Kind {
    Image,
    Video,
    Other,
}

fn media_kind(uri: &str) -> Kind {
    let ext = uri
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "jpg" | "jpeg" | "png" | "webp" => Kind::Image,
        "mp4" | "mov" | "m4v" | "webm" => Kind::Video,
        _ => Kind::Other,
    }
}

fn str_field<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

/// Read one post object; `None` if it is not shaped like a post.
fn post_from(v: &Value) -> Option<Post> {
    let media = v.get("media")?.as_array()?;
    let uris: Vec<String> = media
        .iter()
        .filter_map(|m| str_field(m, "uri"))
        .map(str::to_string)
        .collect();
    if uris.is_empty() {
        return None;
    }
    let caption = str_field(v, "title")
        .or_else(|| media.iter().find_map(|m| str_field(m, "title")))
        .map(fix_mojibake)
        .unwrap_or_default();
    let posted_at = v
        .get("creation_timestamp")
        .and_then(Value::as_i64)
        .or_else(|| {
            media
                .iter()
                .find_map(|m| m.get("creation_timestamp").and_then(Value::as_i64))
        });
    let mut post = Post {
        key: source_key(posted_at, &uris),
        caption,
        posted_at,
        images: Vec::new(),
        videos: 0,
        other: 0,
    };
    for uri in uris {
        match media_kind(&uri) {
            Kind::Image => post.images.push(uri),
            Kind::Video => post.videos += 1,
            Kind::Other => post.other += 1,
        }
    }
    Some(post)
}

/// Parse a posts file. Accepts a list of posts or an object holding such
/// lists (e.g. `{"ig_reels_media": [...]}`).
pub fn parse_posts(json: &[u8]) -> anyhow::Result<Vec<Post>> {
    let v: Value = serde_json::from_slice(json)?;
    let lists: Vec<&Vec<Value>> = match &v {
        Value::Array(a) => vec![a],
        Value::Object(o) => o.values().filter_map(Value::as_array).collect(),
        _ => Vec::new(),
    };
    Ok(lists.into_iter().flatten().filter_map(post_from).collect())
}

/// Is a media path from the export safe to look up (relative, no `..`)?
pub fn safe_uri(uri: &str) -> bool {
    !uri.is_empty()
        && !uri.starts_with('/')
        && !uri.contains('\\')
        && !uri.contains(':')
        && uri
            .split('/')
            .all(|p| !p.is_empty() && p != "." && p != "..")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How Instagram writes "Käsespätzle 🧀" into its JSON.
    fn as_instagram(s: &str) -> String {
        s.bytes().map(|b| format!("\\u{b:04x}")).collect()
    }

    #[test]
    fn mojibake_is_repaired() {
        let raw = format!(
            r#"["{}"]"#,
            as_instagram("Käsespätzle mit Röstzwiebeln 🧀 – süß")
        );
        let v: Vec<String> = serde_json::from_str(&raw).unwrap();
        assert_ne!(v[0], "Käsespätzle mit Röstzwiebeln 🧀 – süß");
        assert_eq!(fix_mojibake(&v[0]), "Käsespätzle mit Röstzwiebeln 🧀 – süß");
        // Correct text stays untouched, also with characters above U+00FF.
        for ok in ["plain", "Grüße 👋", "Crème brûlée", "naïve ½"] {
            assert_eq!(fix_mojibake(ok), ok);
        }
        // Latin-1 text that is not valid UTF-8 as bytes stays as it is.
        assert_eq!(fix_mojibake("Ä la carte"), "Ä la carte");
    }

    #[test]
    fn posts_files_are_recognised() {
        for p in [
            "content/posts_1.json",
            "your_instagram_activity/content/posts_12.json",
            "export/your_instagram_activity/media/posts_1.json",
            "posts.json",
            "your_instagram_activity/content/reels.json",
        ] {
            assert!(is_posts_file(p), "{p}");
        }
        for p in [
            "posts_viewed.json",
            "content/stories.json",
            "media/posts/202301/1.jpg",
            "posts_1.html",
            "liked_posts.json",
        ] {
            assert!(!is_posts_file(p), "{p}");
        }
    }

    #[test]
    fn posts_are_parsed() {
        let caption = as_instagram("Spätzle 🧀\n\n200 g Mehl\n2 Eier");
        let json = format!(
            r#"[
              {{"media": [{{"uri": "media/posts/202301/a.jpg", "creation_timestamp": 1673000000,
                           "title": "{caption}"}}]}},
              {{"media": [{{"uri": "media/posts/202302/b.jpg", "creation_timestamp": 1675000000, "title": ""}},
                          {{"uri": "media/posts/202302/c.webp", "creation_timestamp": 1675000000, "title": ""}},
                          {{"uri": "media/posts/202302/d.mp4", "creation_timestamp": 1675000000, "title": ""}},
                          {{"uri": "media/posts/202302/e.heic", "creation_timestamp": 1675000000, "title": ""}}],
                "title": "Carousel", "creation_timestamp": 1675000000}},
              {{"something": "else"}}
            ]"#
        );
        let posts = parse_posts(json.as_bytes()).unwrap();
        assert_eq!(posts.len(), 2);
        assert_eq!(posts[0].caption, "Spätzle 🧀\n\n200 g Mehl\n2 Eier");
        assert_eq!(posts[0].posted_at, Some(1673000000));
        assert_eq!(posts[0].images, ["media/posts/202301/a.jpg"]);
        assert_eq!(posts[1].caption, "Carousel");
        assert_eq!(posts[1].images.len(), 2);
        assert_eq!((posts[1].videos, posts[1].other), (1, 1));
        assert!(posts[0].key.starts_with("ig:"));
        assert_ne!(posts[0].key, posts[1].key);
        // The same post in a later export gets the same key.
        assert_eq!(parse_posts(json.as_bytes()).unwrap()[1].key, posts[1].key);

        let wrapped = r#"{"ig_reels_media": [{"media": [{"uri": "media/reels/x.mp4",
            "creation_timestamp": 1, "title": "Reel"}]}]}"#;
        let reels = parse_posts(wrapped.as_bytes()).unwrap();
        assert_eq!(reels.len(), 1);
        assert_eq!((reels[0].caption.as_str(), reels[0].videos), ("Reel", 1));
    }

    #[test]
    fn media_paths_must_stay_inside_the_export() {
        assert!(safe_uri("media/posts/202301/a.jpg"));
        for bad in [
            "",
            "/etc/passwd",
            "../x.jpg",
            "media/../../x.jpg",
            "C:/x.jpg",
            "a//b.jpg",
        ] {
            assert!(!safe_uri(bad), "{bad}");
        }
    }
}
