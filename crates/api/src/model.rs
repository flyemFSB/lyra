use std::borrow::Cow;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::codec;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Song {
    pub name: String,
    pub singer: String,
    pub hash: String,
    pub album_id: String,
    pub album_audio_id: String,
    pub album_name: String,
    pub duration_ms: u64,
    pub fileid: i64,
    pub mixsongid: i64,
    pub privilege: i64,
    pub cover: String,
    pub quality: String,
}

impl Song {
    #[must_use]
    pub fn from_value(value: &Value) -> Option<Self> {
        let hash = codec::pick_str_paths_cow(
            value,
            &[
                &["hash"],
                &["filehash"],
                &["audio_hash"],
                &["audio_info", "hash"],
                &["trans_param", "hash"],
            ],
        )
        .to_lowercase();
        let mut name = codec::pick_str_cow(value, &["songname", "song_name", "name", "filename", "audio_name"]);
        if hash.is_empty() && name.is_empty() {
            return None;
        }
        let mut duration_raw = codec::pick_i64(
            value,
            &[
                "time_length",
                "timelength",
                "timelen",
                "timelen_ms",
                "Duration",
                "duration",
                "duration_ms",
                "time_len",
                "interval",
                "timelength_320",
                "time_length_320",
                "timelength_128",
                "time_length_128",
            ],
        );
        if duration_raw == 0 {
            duration_raw = codec::pick_i64_paths(
                value,
                &[
                    &["audio_info", "time_length"],
                    &["audio_info", "timelength"],
                    &["audio_info", "timelen"],
                    &["audio_info", "duration"],
                    &["trans_param", "time_length"],
                    &["trans_param", "timelength"],
                    &["trans_param", "duration"],
                ],
            );
        }
        let duration_ms = normalise_duration(duration_raw);
        let album_id = scalar_of(codec::pick(value, &["album_id", "albumid"]));
        let album_id = if album_id.is_empty() {
            scalar_of(codec::pick_path(value, &["trans_param", "album_id"]))
        } else {
            album_id
        };
        let album_audio_id = codec::pick_str_cow(
            value,
            &[
                "album_audio_id",
                "album_audioid",
                "mixsongid",
                "mix_song_id",
                "add_mixsongid",
                "emixsongid",
            ],
        )
        .into_owned();
        let cover = codec::pick_str_paths_cow(
            value,
            &[
                &["trans_param", "union_cover"],
                &["trans_param", "sizable_cover"],
                &["trans_param", "cover"],
                &["trans_param", "cdn_pic"],
                &["album_info", "sizable_cover"],
                &["album_info", "cover"],
                &["album_info", "album_img"],
                &["album_info", "pic"],
                &["album_info", "img"],
                &["album_info", "image"],
                &["album_info", "web_album_img"],
                &["union_cover"],
                &["sizable_cover"],
                &["album_sizable_cover"],
                &["cover"],
                &["img"],
                &["image"],
                &["pic"],
                &["album_image"],
                &["album_img"],
                &["album_pic"],
                &["album_cover"],
                &["web_album_img"],
                &["singer_avatar"],
                &["singer_img"],
                &["author_img"],
                &["avatar"],
                &["imgurl"],
            ],
        )
        .into_owned();
        let mut singer = codec::pick_str_cow(
            value,
            &[
                "singername",
                "singer_name",
                "singer",
                "author_name",
                "author",
                "all_audios_singername",
            ],
        )
        .into_owned();

        if let Some((artist_part, title_part)) = name.split_once(" - ") {
            let artist_part = artist_part.trim();
            let title_part = title_part.trim();
            if !artist_part.is_empty() && !title_part.is_empty() {
                if singer.is_empty() {
                    artist_part.clone_into(&mut singer);
                }
                name = Cow::Owned(title_part.to_owned());
            }
        }

        Some(Self {
            name: name.into_owned(),
            singer,
            hash,
            album_id,
            album_audio_id,
            album_name: codec::pick_str_paths_cow(
                value,
                &[
                    &["albumname"],
                    &["album_name"],
                    &["album_info", "album_name"],
                    &["album_info", "name"],
                    &["albuminfo", "album_name"],
                    &["albuminfo", "name"],
                    &["album"],
                ],
            )
            .into_owned(),
            duration_ms,
            fileid: codec::pick_i64(value, &["fileid", "file_id"]),
            mixsongid: codec::pick_i64(value, &["mixsongid", "mix_song_id"]),
            privilege: codec::pick_i64(value, &["privilege", "pay_type"]),
            cover,
            quality: codec::pick_str_cow(value, &["quality", "audio_quality"]).into_owned(),
        })
    }

    #[must_use]
    pub fn list_from(values: &[Value]) -> Vec<Self> {
        let mut songs = Vec::with_capacity(values.len());
        songs.extend(values.iter().filter_map(Self::from_value));
        songs
    }

    #[must_use]
    pub fn display_title(&self) -> &str {
        if let Some((_, title)) = self.name.split_once(" - ") {
            let title = title.trim();
            if !title.is_empty() {
                return title;
            }
        }
        let trimmed = self.name.trim();
        if trimmed.is_empty() { "未知歌曲" } else { trimmed }
    }

    #[must_use]
    pub fn display_singer(&self) -> &str {
        if !self.singer.trim().is_empty() {
            return self.singer.trim();
        }
        if let Some((artist, _)) = self.name.split_once(" - ") {
            let artist = artist.trim();
            if !artist.is_empty() {
                return artist;
            }
        }
        "未知歌手"
    }

    #[must_use]
    pub fn cover_at(&self, size: u32) -> String {
        if self.cover.is_empty() {
            return String::new();
        }
        self.cover.replace("{size}", &size.to_string())
    }
}

fn normalise_duration(value: i64) -> u64 {
    if value <= 0 {
        0
    } else if value < 1_000 {
        u64::try_from(value).unwrap_or(0) * 1_000
    } else {
        u64::try_from(value).unwrap_or(0)
    }
}

fn scalar_of(value: Option<&Value>) -> String {
    value
        .filter(|v| !v.is_object() && !v.is_array())
        .map(codec::as_str_cow)
        .unwrap_or_default()
        .into_owned()
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Playlist {
    pub listid: String,
    pub name: String,
    pub count: u64,
    pub kind: i64,
    pub global_collection_id: String,
    pub cover: String,
}

impl Playlist {
    pub const LIKED_LISTID: &'static str = "2";

    #[must_use]
    pub fn from_value(value: &Value) -> Option<Self> {
        let listid = codec::pick_str(value, &["listid", "list_id", "specialid", "id"]);
        if listid.is_empty() {
            return None;
        }
        Some(Self {
            listid,
            name: strip_highlight(&codec::pick_str_cow(
                value,
                &["name", "listname", "list_name", "specialname"],
            )),
            count: codec::pick_u64(value, &["count", "song_count", "total"]),
            kind: codec::pick_i64(value, &["type", "list_type"]),
            global_collection_id: codec::pick_str(
                value,
                &["global_collection_id", "global_collectionid", "global_id", "gid"],
            ),
            cover: codec::pick_str_paths(value, &[&["cover"], &["img"], &["pic"]]),
        })
    }

    #[must_use]
    pub fn is_liked(&self) -> bool {
        self.listid == Self::LIKED_LISTID
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[allow(clippy::struct_field_names)]
pub struct Album {
    pub album_id: String,
    pub name: String,
    pub singer: String,
    pub song_count: u64,
    pub publish_time: String,
    pub cover: String,
}

impl Album {
    #[must_use]
    pub fn from_value(value: &Value) -> Option<Self> {
        let album_id = scalar_of(codec::pick(value, &["albumid", "album_id"]));
        let name = strip_highlight(&codec::pick_str_cow(value, &["albumname", "album_name", "name"]));
        if album_id.is_empty() || name.is_empty() {
            return None;
        }
        Some(Self {
            album_id,
            name,
            singer: strip_highlight(&codec::pick_str_cow(value, &["singer", "singername", "author_name"])),
            song_count: codec::pick_u64(value, &["songcount", "song_count", "count"]),
            publish_time: codec::pick_str(value, &["publish_time", "publish_date"]),
            cover: codec::pick_str_paths(value, &[&["img"], &["cover"], &["pic"]]),
        })
    }

    #[must_use]
    pub fn cover_at(&self, size: u32) -> String {
        self.cover.replace("{size}", &size.to_string())
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Artist {
    pub artist_id: String,
    pub name: String,
    pub song_count: u64,
    pub album_count: u64,
    pub fans: u64,
    pub avatar: String,
}

impl Artist {
    #[must_use]
    pub fn from_value(value: &Value) -> Option<Self> {
        let artist_id = scalar_of(codec::pick(value, &["AuthorId", "authorid", "author_id", "singerid"]));
        let name = strip_highlight(&codec::pick_str_cow(
            value,
            &["AuthorName", "author_name", "singername", "name"],
        ));
        if artist_id.is_empty() || name.is_empty() {
            return None;
        }
        Some(Self {
            artist_id,
            name,
            song_count: codec::pick_u64(value, &["AudioCount", "audio_count", "song_count"]),
            album_count: codec::pick_u64(value, &["AlbumCount", "album_count"]),
            fans: codec::pick_u64(value, &["FansNum", "fans_num", "fans"]),
            avatar: codec::pick_str(value, &["Avatar", "FirstFrameImage", "avatar", "img"]),
        })
    }

    #[must_use]
    pub fn avatar_at(&self, size: u32) -> String {
        self.avatar.replace("{size}", &size.to_string())
    }
}

fn strip_highlight(text: &str) -> String {
    if text.contains("<em>") || text.contains("</em>") {
        text.replace("<em>", "").replace("</em>", "")
    } else {
        text.to_owned()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Station {
    pub fmid: String,
    pub name: String,
    pub classid: String,
    pub cover: String,
    pub banner: String,
    pub heat: u64,
    pub description: String,
}

impl Station {
    #[must_use]
    pub fn from_value(value: &Value) -> Option<Self> {
        let fmid = codec::pick_str(value, &["fmid", "fm_id", "id"]);
        if fmid.is_empty() {
            return None;
        }
        Some(Self {
            fmid,
            name: codec::pick_str(value, &["fmname", "name", "fm_name"]),
            classid: codec::pick_str(value, &["classid", "class_id"]),
            cover: codec::pick_str_paths(value, &[&["imgurl"], &["cover"], &["img"]]),
            banner: codec::pick_str(value, &["banner", "bannerurl"]),
            heat: codec::pick_u64(value, &["heat", "hot", "playcount"]),
            description: codec::pick_str(value, &["description", "desc", "intro"]),
        })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StationClass {
    pub classid: String,
    pub name: String,
    pub count: u64,
    pub stations: Vec<Station>,
}

impl StationClass {
    #[must_use]
    pub fn from_value(value: &Value) -> Option<Self> {
        let classid = codec::pick_str(value, &["classid", "class_id", "id"]);
        if classid.is_empty() {
            return None;
        }
        Some(Self {
            classid,
            name: codec::pick_str(value, &["classname", "name", "class_name"]),
            count: codec::pick_u64(value, &["class_count", "count", "total"]),
            stations: codec::find_array(value, &["fmlist", "fm_list", "list"])
                .map(|items| items.iter().filter_map(Station::from_value).collect())
                .unwrap_or_default(),
        })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SongUrl {
    pub url: String,
    pub backup_urls: Vec<String>,
    pub ext: String,
    pub quality: String,
    pub size: u64,
    pub duration_ms: u64,
    pub hash: String,
    pub preview_ms: u64,
}

impl SongUrl {
    #[must_use]
    pub fn blob_key(&self, requested: &str) -> String {
        let base = if self.hash.is_empty() {
            requested
        } else {
            self.hash.as_str()
        };
        if self.preview_ms == 0 {
            base.to_owned()
        } else {
            format!("{base}_preview")
        }
    }

    #[must_use]
    pub fn from_value(value: &Value) -> Option<Self> {
        let mut urls: Vec<String> = Vec::new();
        let mut node_meta: Option<&Value> = None;
        for item in codec::find_array(value, &["url", "urls", "play_url"])
            .into_iter()
            .flatten()
            .chain(
                codec::find_array(value, &["backupUrl", "backup_urls"])
                    .into_iter()
                    .flatten(),
            )
        {
            let (url, meta) = match item {
                Value::String(text) => (text.clone(), None),
                other => (codec::pick_str(other, &["url"]), Some(other)),
            };
            if url.is_empty() {
                continue;
            }
            if !urls.contains(&url) {
                urls.push(url);
            }
            if node_meta.is_none() {
                node_meta = meta;
            }
        }
        let mut urls = urls.into_iter();
        let url = urls.next()?;
        let (meta, duration_ms) = node_meta.map_or_else(
            || {
                (
                    value,
                    codec::pick_u64(value, &["timelength", "timelen"]).saturating_mul(1_000),
                )
            },
            |meta| (meta, codec::pick_u64(meta, &["timelength", "timelen", "duration"])),
        );
        Some(Self {
            url,
            backup_urls: urls.collect(),
            ext: codec::pick_str(meta, &["extname", "ext", "filetype"]).to_lowercase(),
            quality: codec::pick_str(meta, &["quality", "quality_name"]),
            size: codec::pick_u64(meta, &["filesize", "size"]),
            duration_ms,
            hash: codec::pick_str(meta, &["hash"]).to_lowercase(),
            preview_ms: 0,
        })
    }

    #[must_use]
    pub fn ext_or_guess(&self) -> String {
        if !self.ext.is_empty() {
            return self.ext.clone();
        }
        for candidate in ["flac", "ogg", "mp3", "m4a", "aac", "wav"] {
            if self.url.contains(candidate) {
                return candidate.to_owned();
            }
        }
        "mp3".to_owned()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LyricLine {
    pub time_ms: u64,
    pub text: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct QualityRight {
    pub quality: String,
    pub exists: bool,
    pub level: i64,
    pub bitrate: u64,
    pub extname: String,
    pub hash: String,
    pub size: u64,
    pub privilege: i64,
    pub status: i64,
    pub need_vip: bool,
    pub no_copyright: bool,
    pub obtainable: bool,
    pub free_listen: bool,
    pub require_vip_type: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SongRights {
    pub hash: String,
    pub name: String,
    pub singer: String,
    pub albumname: String,
    pub free_song: bool,
    pub auth: String,
    pub qualities: Vec<QualityRight>,
    pub free_qualities: Vec<String>,
    pub vip_qualities: Vec<String>,
    pub super_vip_qualities: Vec<String>,
    pub missing_qualities: Vec<String>,
    pub best_free_quality: String,
}

impl SongRights {
    #[must_use]
    pub fn quality(&self, quality: &str) -> Option<&QualityRight> {
        self.qualities.iter().find(|q| q.quality == quality)
    }

    #[must_use]
    pub fn is_no_copyright(&self) -> bool {
        self.qualities.iter().any(|q| q.no_copyright)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VipEntry {
    pub busi_type: String,
    pub product_type: String,
    pub is_vip: bool,
    pub begin_ms: i64,
    pub end_ms: i64,
    pub end_time_str: String,
}

impl VipEntry {
    #[must_use]
    pub fn is_active_at(&self, now_ms: i64) -> bool {
        if self.end_ms > 0 {
            return now_ms < self.end_ms && (self.begin_ms == 0 || now_ms >= self.begin_ms);
        }
        self.is_vip
    }
}

fn parse_time_ms(v: &Value, keys: &[&str]) -> i64 {
    for key in keys {
        if let Some(val) = v.get(*key) {
            if let Some(n) = val.as_i64()
                && n > 0
            {
                return if n > 1_000_000_000_000 { n } else { n * 1000 };
            }
            if let Some(s) = val.as_str() {
                let s = s.trim();
                if s.is_empty() {
                    continue;
                }
                if let Ok(n) = s.parse::<i64>()
                    && n > 0
                {
                    return if n > 1_000_000_000_000 { n } else { n * 1000 };
                }
                if let Ok(dt) = chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S")
                    && let Some(cst) = chrono::FixedOffset::east_opt(8 * 3600)
                    && let Some(dt_cst) = dt.and_local_timezone(cst).single()
                {
                    return dt_cst.timestamp_millis();
                }
            }
        }
    }
    0
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VipStatus {
    pub entries: Vec<VipEntry>,
}

impl VipStatus {
    #[must_use]
    pub fn from_value(value: &Value) -> Self {
        let entries = codec::find_array(value, &["busi_vip", "vip_list", "list"])
            .map(|items| {
                items
                    .iter()
                    .map(|item| {
                        let is_vip = codec::pick_i64(item, &["is_vip"]) == 1;
                        let end_time_str = codec::pick_str(item, &["vip_end_time", "end_time", "end"]);
                        VipEntry {
                            busi_type: codec::pick_str(item, &["busi_type", "busitype"]),
                            product_type: codec::pick_str(item, &["product_type", "producttype"]),
                            is_vip,
                            begin_ms: parse_time_ms(item, &["vip_begin_time", "begin_time", "begin"]),
                            end_ms: parse_time_ms(item, &["vip_end_time", "end_time", "end"]),
                            end_time_str,
                        }
                    })
                    .collect()
            })
            .unwrap_or_default();
        Self { entries }
    }

    #[must_use]
    pub fn concept(&self) -> Option<&VipEntry> {
        let now = crate::spec::now_millis();
        self.entries
            .iter()
            .find(|e| {
                e.busi_type.eq_ignore_ascii_case("concept")
                    && (e.product_type.eq_ignore_ascii_case("svip") || e.product_type.eq_ignore_ascii_case("tvip"))
                    && e.is_active_at(now)
            })
            .or_else(|| {
                self.entries.iter().find(|e| {
                    e.busi_type.eq_ignore_ascii_case("concept")
                        && (e.product_type.eq_ignore_ascii_case("svip") || e.product_type.eq_ignore_ascii_case("tvip"))
                })
            })
    }

    #[must_use]
    pub fn is_concept_active(&self) -> bool {
        let now = crate::spec::now_millis();
        self.concept().is_some_and(|e| e.is_active_at(now))
    }

    #[must_use]
    pub fn concept_expires_at(&self) -> Option<i64> {
        self.concept().map(|e| e.end_ms)
    }

    #[must_use]
    pub fn concept_natural_day_expires(&self) -> Option<String> {
        let end_ms = self.concept()?.end_ms;
        if end_ms <= 0 {
            return None;
        }
        let end_ms = end_ms.min(day_end_ms(crate::spec::now_millis()));
        let time_of_day = (end_ms + CST_OFFSET_MS).rem_euclid(DAY_MS);
        let (hours, minutes) = (time_of_day / HOUR_MS, time_of_day % HOUR_MS / MINUTE_MS);
        Some(format!("今日 {hours:02}:{minutes:02}"))
    }
}

const CST_OFFSET_MS: i64 = 8 * HOUR_MS;
const MINUTE_MS: i64 = 60_000;
const HOUR_MS: i64 = 60 * MINUTE_MS;
const DAY_MS: i64 = 24 * HOUR_MS;

fn day_end_ms(now_ms: i64) -> i64 {
    (now_ms + CST_OFFSET_MS).div_euclid(DAY_MS) * DAY_MS - CST_OFFSET_MS + DAY_MS - 1
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub cursor: Option<String>,
    pub meta: Value,
}

impl<T> Page<T> {
    #[must_use]
    pub fn single(items: Vec<T>) -> Self {
        Self {
            items,
            cursor: None,
            meta: Value::Null,
        }
    }

    #[must_use]
    pub fn has_more(&self) -> bool {
        self.cursor.as_ref().is_some_and(|c| !c.is_empty())
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use serde_json::json;

    #[test]
    fn normalizes_a_pubsongs_style_song() {
        let value = json!({
            "name": "夜曲", "singername": "周杰伦", "hash": "ABC123DEF",
            "album_id": "1234", "audio_id": 98765, "mixsongid": 424242,
            "fileid": 777, "timelen": 226000,
            "trans_param": {"union_cover": "http://imge.kugou.com/stdmusic/{size}/x.jpg"}
        });
        let song = Song::from_value(&value).unwrap();
        assert_eq!(song.name, "夜曲");
        assert_eq!(song.hash, "abc123def", "hash 必须小写");
        assert_eq!(song.duration_ms, 226_000);
        assert_eq!(song.fileid, 777);
        assert_eq!(song.album_audio_id, "424242");
        assert_eq!(song.cover_at(240), "http://imge.kugou.com/stdmusic/240/x.jpg");
    }

    #[test]
    fn blob_key_prefers_the_upstream_variant_hash() {
        let mut url = SongUrl {
            hash: "variant".to_owned(),
            ..SongUrl::default()
        };
        assert_eq!(
            url.blob_key("requested"),
            "variant",
            "有变体 hash 时必须用它做内容寻址键"
        );
        url.hash.clear();
        assert_eq!(url.blob_key("requested"), "requested", "缺失时必须回退到请求 hash");
        url.preview_ms = 60_000;
        assert_eq!(url.blob_key("requested"), "requested_preview");
    }

    #[test]
    fn durations_are_normalised_from_seconds_and_milliseconds() {
        assert_eq!(
            Song::from_value(&json!({"hash": "a", "timelen": 225_000}))
                .unwrap()
                .duration_ms,
            225_000
        );
        assert_eq!(
            Song::from_value(&json!({"hash": "a", "Duration": 225}))
                .unwrap()
                .duration_ms,
            225_000
        );
        assert_eq!(
            Song::from_value(&json!({"hash": "a", "timelen": 225}))
                .unwrap()
                .duration_ms,
            225_000
        );
        assert_eq!(
            Song::from_value(&json!({"hash": "a", "Duration": 226_000}))
                .unwrap()
                .duration_ms,
            226_000
        );
        assert_eq!(Song::from_value(&json!({"hash": "a"})).unwrap().duration_ms, 0);
        assert_eq!(
            Song::from_value(&json!({"hash": "a", "timelen": 0}))
                .unwrap()
                .duration_ms,
            0
        );
    }

    #[test]
    fn album_id_never_becomes_a_serialised_object() {
        let value = json!({"hash": "a", "album_id": {"language": "国语"}, "trans_param": {"album_id": 42}});
        assert_eq!(Song::from_value(&value).unwrap().album_id, "42");
        let nested = json!({"hash": "a", "trans_param": {"album_id": "77"}});
        assert_eq!(Song::from_value(&nested).unwrap().album_id, "77");
    }

    #[test]
    fn album_name_comes_from_the_nested_albuminfo_object() {
        let playlist = json!({"songname": "x", "hash": "AB", "album_id": "967638",
            "albuminfo": {"name": "Love", "id": 967638, "publish": 1}});
        assert_eq!(Song::from_value(&playlist).unwrap().album_name, "Love");

        let explicit = json!({"songname": "x", "hash": "AB", "albumname": "顶层专辑",
            "albuminfo": {"name": "嵌套专辑"}});
        assert_eq!(Song::from_value(&explicit).unwrap().album_name, "顶层专辑");
        let empty_nested = json!({"songname": "x", "hash": "AB", "albuminfo": {"name": ""}});
        assert_eq!(Song::from_value(&empty_nested).unwrap().album_name, "");
    }

    #[test]
    fn song_rights_surface_the_no_copyright_flag() {
        let rights = SongRights {
            qualities: vec![QualityRight {
                quality: "128".to_owned(),
                exists: true,
                no_copyright: true,
                ..QualityRight::default()
            }],
            ..SongRights::default()
        };
        assert!(rights.is_no_copyright());
        assert!(!SongRights::default().is_no_copyright());
    }

    #[test]
    fn album_audio_id_never_comes_from_audio_id() {
        let from_playlist = json!({"songname": "x", "hash": "AB", "audio_id": 301_293_698, "mixsongid": 39_612_569});
        assert_eq!(Song::from_value(&from_playlist).unwrap().album_audio_id, "39612569");

        let only_audio_id = json!({"songname": "x", "hash": "AB", "audio_id": 301_293_698});
        assert_eq!(Song::from_value(&only_audio_id).unwrap().album_audio_id, "");

        let explicit = json!({"songname": "x", "hash": "AB", "album_audio_id": 777, "mixsongid": 1});
        assert_eq!(Song::from_value(&explicit).unwrap().album_audio_id, "777");
    }

    #[test]
    fn normalizes_alternative_field_names() {
        let value = json!({"songname": "x", "author_name": "y", "audio_info": {"hash": "AB"}});
        let song = Song::from_value(&value).unwrap();
        assert_eq!(song.name, "x");
        assert_eq!(song.singer, "y");
        assert_eq!(song.hash, "ab");
        assert_eq!(song.duration_ms, 0);
    }

    #[test]
    fn separates_compound_song_name_into_title_and_singer() {
        let value = json!({"name": "周杰伦 - 晴天", "hash": "AB"});
        let song = Song::from_value(&value).unwrap();
        assert_eq!(song.name, "晴天");
        assert_eq!(song.singer, "周杰伦");
        assert_eq!(song.display_title(), "晴天");
        assert_eq!(song.display_singer(), "周杰伦");

        let with_singer = json!({"name": "周杰伦 - 晴天", "singername": "周杰伦", "hash": "AB"});
        let song2 = Song::from_value(&with_singer).unwrap();
        assert_eq!(song2.name, "晴天");
        assert_eq!(song2.singer, "周杰伦");

        let legacy = Song {
            name: "周杰伦 - 晴天".to_owned(),
            singer: String::new(),
            ..Song::default()
        };
        assert_eq!(legacy.display_title(), "晴天");
        assert_eq!(legacy.display_singer(), "周杰伦");

        let unknown = Song {
            name: "七里香".to_owned(),
            singer: String::new(),
            ..Song::default()
        };
        assert_eq!(unknown.display_title(), "七里香");
        assert_eq!(unknown.display_singer(), "未知歌手");
    }

    #[test]
    fn rejects_empty_objects() {
        assert!(Song::from_value(&json!({})).is_none());
        assert!(Playlist::from_value(&json!({"name": "no id"})).is_none());
        assert!(Station::from_value(&json!({"name": "no fmid"})).is_none());
    }

    #[test]
    fn liked_playlist_is_listid_two() {
        let p = Playlist::from_value(&json!({"listid": 2, "name": "我喜欢"})).unwrap();
        assert!(p.is_liked());
        assert_eq!(p.listid, "2");
    }

    #[test]
    fn song_url_prefers_the_first_url_with_a_value() {
        let value = json!({"data": {"url": [
            {"url": "", "extname": "mp3"},
            {"url": "http://fs.youthandroid2.kugou.com/x.flac", "extname": "flac", "filesize": 40_000_000, "timelength": 226000, "hash": "AB"}
        ]}});
        let url = SongUrl::from_value(&value).unwrap();
        assert_eq!(url.ext, "flac");
        assert_eq!(url.ext_or_guess(), "flac");
        assert_eq!(url.size, 40_000_000);
        assert_eq!(url.hash, "ab");
        assert!(url.backup_urls.is_empty());
    }

    #[test]
    fn song_url_reads_the_string_array_form_used_by_tracker_v5() {
        let value = json!({
            "status": 1,
            "url": ["http://fs.youthandroid2.kugou.com/a.ogg", "http://fs.youthandroid.kugou.com/a.ogg"],
            "backupUrl": ["http://fs.youthandroid.kugou.com/a.ogg"],
            "extName": "ogg",
            "fileSize": 1_757_029,
            "timeLength": 146,
            "hash": "AB5791AA979A51AA86F6E7BAC7D088F6"
        });
        let url = SongUrl::from_value(&value).unwrap();
        assert_eq!(url.url, "http://fs.youthandroid2.kugou.com/a.ogg");
        assert_eq!(url.backup_urls, vec!["http://fs.youthandroid.kugou.com/a.ogg"]);
        assert_eq!(url.ext, "ogg");
        assert_eq!(url.size, 1_757_029);
        assert_eq!(url.duration_ms, 146_000, "顶层 timeLength 是秒");
        assert_eq!(url.hash, "ab5791aa979a51aa86f6e7bac7d088f6");
    }

    #[test]
    fn song_url_backup_nodes_are_collected() {
        let value = json!({"url": [
            {"url": "http://a/1.flac", "extname": "flac"},
            {"url": "http://b/1.flac"},
            {"url": "http://c/1.flac"}
        ]});
        let url = SongUrl::from_value(&value).unwrap();
        assert_eq!(url.url, "http://a/1.flac");
        assert_eq!(url.backup_urls, vec!["http://b/1.flac", "http://c/1.flac"]);
    }

    #[test]
    fn song_url_guesses_extension_from_the_path() {
        let url = SongUrl {
            url: "http://x/y/ap3116_us1_quflac_pa967177915.flac".to_owned(),
            ..SongUrl::default()
        };
        assert_eq!(url.ext_or_guess(), "flac");
        assert_eq!(SongUrl::default().ext_or_guess(), "mp3");
    }

    #[test]
    fn vip_status_uses_busi_vip_not_top_level_flags() {
        let value = json!({
            "status": 1, "vip_type": 0, "is_vip": 0,
            "data": {"busi_vip": [
                {"busi_type": "concept", "product_type": "svip", "vip_begin_time": 1000, "vip_end_time": 4102444800000_i64},
                {"busi_type": "tvip", "product_type": "svip", "vip_begin_time": 0, "vip_end_time": 0}
            ]}
        });
        let vip = VipStatus::from_value(&value);
        assert_eq!(vip.entries.len(), 2);
        assert!(vip.is_concept_active(), "必须看 busi_vip 而不是顶层 vip_type");
        assert_eq!(vip.concept_expires_at(), Some(4_102_444_800_000));
    }

    #[test]
    fn vip_status_is_inactive_when_expired() {
        let value = json!({"data": {"busi_vip": [
            {"busi_type": "concept", "product_type": "svip", "vip_begin_time": 0, "vip_end_time": 1}
        ]}});
        assert!(!VipStatus::from_value(&value).is_concept_active());
    }

    #[test]
    fn natural_day_end_is_the_last_millisecond_of_beijing_day() {
        assert_eq!(day_end_ms(1_792_561_281_000), 1_792_598_399_999);
        assert_eq!(day_end_ms(1_792_598_399_999), 1_792_598_399_999);
    }

    #[test]
    fn vip_expiry_is_clamped_into_the_natural_day() {
        let end_ms = crate::spec::now_millis() + DAY_MS;
        let value = json!({"data": {"busi_vip": [
            {"busi_type": "concept", "product_type": "svip", "vip_begin_time": 1, "vip_end_time": end_ms}
        ]}});
        assert_eq!(
            VipStatus::from_value(&value).concept_natural_day_expires().as_deref(),
            Some("今日 23:59")
        );
    }

    #[test]
    fn page_cursor_semantics() {
        let page: Page<Song> = Page::single(vec![]);
        assert!(!page.has_more());
        let paged = Page {
            items: vec![],
            cursor: Some("s=5".to_owned()),
            meta: Value::Null,
        };
        assert!(paged.has_more());
        assert!(
            !Page::<Song> {
                cursor: Some(String::new()),
                ..paged
            }
            .has_more()
        );
    }

    #[test]
    fn test_song_duration_from_various_fields() {
        let json_time_length = json!({
            "songname": "默契",
            "hash": "EA5F68BBA10C12AEBE810360A515CD82",
            "author_name": "海南小崇",
            "time_length": 208
        });
        let song = Song::from_value(&json_time_length).unwrap();
        assert_eq!(song.duration_ms, 208_000);

        let json_timelength_fallback = json!({
            "songname": "晴天",
            "hash": "DF1CBA1FFC7EE33989069D80CBE5C064",
            "timelength_320": 269
        });
        let song2 = Song::from_value(&json_timelength_fallback).unwrap();
        assert_eq!(song2.duration_ms, 269_000);

        let json_nested = json!({
            "songname": "七里香",
            "hash": "EB63DFC82FA0FC03EE58A5DA1F2DFF78",
            "audio_info": {
                "time_length": 299
            }
        });
        let song3 = Song::from_value(&json_nested).unwrap();
        assert_eq!(song3.duration_ms, 299_000);
    }
}
