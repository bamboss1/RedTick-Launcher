//! Only search is wired to IPC. The remaining Core v1 requests are deliberately
//! private until the provider grants access and distribution terms are checked.
use super::Provider::Curseforge;
use super::{check_limit, delay, ident, string, Check, Value, BAD, INVALID, LIMIT, NETWORK, UA};
use serde_json::json;
use std::{sync::LazyLock, time::Duration};
use ureq::http::HeaderValue;
use url::Url;

const PENDING: &str = "CurseForge API 正在等待审核。请先使用官方页面。";
const MISSING: &str = "本机尚未配置有效的 CurseForge API 密钥，请使用官方页面。";
const REFUSED: &str = "CurseForge 拒绝访问。请核对应用授权或密钥是否失效。";
const UNAVAILABLE: &str = "未提供第三方下载地址，请在 CurseForge 官方页面检查文件。";
const RESTRICTED: &str = "作者未允许第三方分发，请前往 CurseForge 官方页面。";
const PAGE: usize = 50;
const MAX: usize = 10_000;

// A dedicated transport avoids forwarding a key to a proxy or following a
// download URL. The only body permitted is a list of numeric fingerprints.
static CLIENT: LazyLock<ureq::Agent> = LazyLock::new(|| {
    LazyLock::force(&super::NET); // initialize RedTick's TLS provider
    ureq::Agent::config_builder()
        .https_only(true)
        .proxy(None)
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(20)))
        .user_agent(UA)
        .build()
        .into()
});
fn credential(approved: Option<&str>, read: impl FnOnce() -> Option<String>) -> Check<HeaderValue> {
    if approved != Some("1") {
        return Err(PENDING);
    }
    let key = read()
        .filter(|s| !s.is_empty() && s.len() <= 1024 && s.bytes().all(|b| b.is_ascii_graphic()))
        .ok_or(MISSING)?;
    let mut header = HeaderValue::from_bytes(key.as_bytes()).map_err(|_| MISSING)?;
    header.set_sensitive(true);
    Ok(header)
}

#[derive(Clone, Copy)]
#[cfg_attr(
    not(test),
    allow(
        dead_code,
        reason = "Only search is enabled for the initial read-only integration"
    )
)]
enum Endpoint<'a> {
    Categories,
    Search {
        q: &'a str,
        page: usize,
        game: Option<&'a str>,
        category: Option<u32>,
    },
    Project(u32),
    Files(u32, usize),
    File(u32, u32),
    DownloadUrl(u32, u32),
    Fingerprints(&'a [u32]),
}

fn id(value: u32) -> Check<u32> {
    if (1..=i32::MAX as u32).contains(&value) {
        Ok(value)
    } else {
        Err(INVALID)
    }
}
fn number(value: &Value) -> Check<u32> {
    value
        .as_u64()
        .and_then(|v| u32::try_from(v).ok())
        .and_then(|v| id(v).ok())
        .ok_or(BAD)
}
fn offset(page: usize) -> Check<usize> {
    page.checked_mul(PAGE)
        .filter(|index| *index <= MAX - PAGE)
        .ok_or(INVALID)
}
impl Endpoint<'_> {
    fn request(self) -> Check<(Url, Option<Value>)> {
        let path = match self {
            Self::Categories => "categories".into(),
            Self::Search { .. } => "mods/search".into(),
            Self::Project(p) => format!("mods/{}", id(p)?),
            Self::Files(p, _) => format!("mods/{}/files", id(p)?),
            Self::File(p, f) => format!("mods/{}/files/{}", id(p)?, id(f)?),
            Self::DownloadUrl(p, f) => format!("mods/{}/files/{}/download-url", id(p)?, id(f)?),
            Self::Fingerprints(_) => "fingerprints/432".into(),
        };
        let mut url =
            Url::parse(&format!("https://api.curseforge.com/v1/{path}")).map_err(|_| INVALID)?;
        if matches!(self, Self::Categories | Self::Search { .. }) {
            url.query_pairs_mut().append_pair("gameId", "432");
        }
        if let Self::Search {
            q, game, category, ..
        } = self
        {
            if q.chars().count() > 150 || q.chars().any(char::is_control) {
                return Err(INVALID);
            }
            if !q.is_empty() {
                url.query_pairs_mut().append_pair("searchFilter", q);
            }
            if let Some(v) = game.filter(|s| !s.is_empty()) {
                if !ident(v) {
                    return Err(INVALID);
                }
                url.query_pairs_mut().append_pair("gameVersion", v);
            }
            if let Some(c) = category {
                url.query_pairs_mut()
                    .append_pair("categoryId", &id(c)?.to_string());
            }
        }
        if let Self::Search { page, .. } | Self::Files(_, page) = self {
            url.query_pairs_mut()
                .append_pair("index", &offset(page)?.to_string())
                .append_pair("pageSize", &PAGE.to_string());
        }
        let body = if let Self::Fingerprints(list) = self {
            if list.is_empty() || list.len() > 1000 {
                return Err(INVALID);
            }
            Some(json!({"fingerprints":list}))
        } else {
            None
        };
        Ok((url, body))
    }

    fn execute(self) -> Check<Value> {
        let key = credential(option_env!("REDTICK_CURSEFORGE_APPROVED"), || {
            std::env::var("CURSEFORGE_API_KEY").ok()
        })?;
        let (url, body) = self.request()?;
        check_limit(Curseforge)?;
        let mut response = match body {
            Some(data) => CLIENT
                .post(url.as_str())
                .header("x-api-key", key.clone())
                .header("Accept", "application/json")
                .header("Content-Type", "application/json")
                .send(data.to_string()),
            None => CLIENT
                .get(url.as_str())
                .header("x-api-key", key.clone())
                .header("Accept", "application/json")
                .call(),
        }
        .map_err(|_| NETWORK)?;
        let status = response.status().as_u16();
        let header = |name: &str| {
            response
                .headers()
                .get(name)
                .and_then(|v| v.to_str().ok()?.parse::<u64>().ok())
        };
        if status == 429 || header("x-ratelimit-remaining") == Some(0) {
            delay(Curseforge, header("retry-after").unwrap_or(60));
        }
        status_check(status)?;
        let bytes = response
            .body_mut()
            .with_config()
            .limit(12 * 1024 * 1024)
            .read_to_vec()
            .map_err(|_| BAD)?;
        let decoded = self.parse(&serde_json::from_slice(&bytes).map_err(|_| BAD)?)?;
        if decoded.to_string().contains(key.to_str().map_err(|_| BAD)?) {
            return Err(BAD);
        }
        Ok(decoded)
    }

    fn parse(self, response: &Value) -> Check<Value> {
        let data = &response["data"];
        match self {
            Self::Search { page, .. } | Self::Files(_, page) => {
                let index = offset(page)?;
                let pagination = &response["pagination"];
                let total = pagination["totalCount"].as_u64().ok_or(BAD)?;
                let list = data.as_array().ok_or(BAD)?;
                let end = index + list.len();
                if pagination["index"] != index
                    || pagination["pageSize"] != PAGE
                    || pagination["resultCount"] != list.len()
                    || list.len() > PAGE
                    || ((end as u64) < total && list.len() != PAGE)
                {
                    return Err(BAD);
                }
                let mut rows = Vec::with_capacity(list.len());
                for item in list {
                    rows.push(if let Self::Files(p, _) = self {
                        file(item, p, None)?
                    } else {
                        project(item, None)?
                    });
                }
                Ok(
                    json!({"rows":rows,"more":end<MAX&&(end as u64)<total,"total":total,"limited":total>MAX as u64}),
                )
            }
            Self::Categories => {
                let mut rows = Vec::new();
                for c in data.as_array().ok_or(BAD)? {
                    if c["gameId"] != 432 {
                        return Err(BAD);
                    }
                    rows.push(json!({"id":number(&c["id"])?,"name":string(c,"name"),"isClass":c["isClass"].as_bool(),"parent":c["parentCategoryId"].as_u64()}));
                }
                Ok(Value::Array(rows))
            }
            Self::Project(p) => project(data, Some(p)),
            Self::File(p, f) => file(data, p, Some(f)),
            Self::DownloadUrl(..) => {
                // The returned location is not a trusted destination. Never return it
                // to IPC, fetch it, infer a CDN URL, or forward the API header.
                let location = data
                    .as_str()
                    .and_then(|s| Url::parse(s).ok())
                    .ok_or(UNAVAILABLE)?;
                if location.scheme() != "https"
                    || location.domain().is_none()
                    || location.password().is_some()
                    || !location.username().is_empty()
                {
                    return Err(UNAVAILABLE);
                }
                Ok(json!({"provided":true}))
            }
            Self::Fingerprints(requested) => {
                let mut rows = Vec::new();
                for matched in data["exactMatches"].as_array().ok_or(BAD)? {
                    let entry = &matched["file"];
                    let fingerprint = entry["fileFingerprint"]
                        .as_u64()
                        .and_then(|n| u32::try_from(n).ok())
                        .ok_or(BAD)?;
                    if !requested.contains(&fingerprint) {
                        return Err(BAD);
                    }
                    rows.push(file(entry, number(&matched["id"])?, None)?);
                }
                // Partial matches do not establish a file's identity.
                Ok(Value::Array(rows))
            }
        }
    }
}

fn status_check(status: u16) -> Check<()> {
    match status {
        200 => Ok(()),
        401 | 403 => Err(REFUSED),
        429 => Err(LIMIT),
        404 => Err("CurseForge 找不到该项目或文件。"),
        _ => Err(NETWORK),
    }
}
fn project(v: &Value, expected: Option<u32>) -> Check<Value> {
    let p = number(&v["id"])?;
    if v["gameId"] != 432 || expected.is_some_and(|n| n != p) || string(v, "name").trim().is_empty()
    {
        return Err(BAD);
    }
    let names = |key: &str| {
        v[key]
            .as_array()
            .into_iter()
            .flatten()
            .map(|a| string(a, "name"))
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
    };
    let authors = names("authors");
    let restricted = v["allowModDistribution"] == false;
    let mut note = string(v, "summary");
    if restricted {
        note = format!("{RESTRICTED} {note}")
    }
    Ok(
        json!({"id":p.to_string(),"title":string(v,"name"),"note":note,"author":authors.join("、"),
        "categories":names("categories"),"downloads":v["downloadCount"].as_u64(),"date":string(v,"dateModified"),
        "restricted":restricted,"versions":[]}),
    )
}
fn file(v: &Value, project: u32, expected: Option<u32>) -> Check<Value> {
    let f = number(&v["id"])?;
    if v["gameId"] != 432 || v["modId"] != project || expected.is_some_and(|n| n != f) {
        return Err(BAD);
    }
    let mut deps = Vec::new();
    for d in v["dependencies"].as_array().ok_or(BAD)? {
        deps.push(
            json!({"id":number(&d["modId"])?,"relation":d["relationType"].as_u64().ok_or(BAD)?}),
        );
    }
    let games = v["gameVersions"]
        .as_array()
        .ok_or(BAD)?
        .iter()
        .filter_map(Value::as_str)
        .collect::<Vec<_>>();
    Ok(
        json!({"project":project,"id":f.to_string(),"name":string(v,"displayName"),"date":string(v,"fileDate"),
        "size":v["fileLength"].as_u64(),"fingerprint":v["fileFingerprint"].as_u64(),"games":games,"deps":deps}),
    )
}

pub(super) fn search(q: &str, page: usize, game: Option<&str>) -> Check<Value> {
    Endpoint::Search {
        q,
        page,
        game,
        category: None,
    }
    .execute()
}

#[cfg(test)]
mod tests {
    use super::*;
    use Endpoint::*;

    #[test]
    fn unapproved_builds_do_not_read_keys_or_authorize() {
        for flag in [None, Some("0"), Some("true")] {
            assert_eq!(
                credential(flag, || panic!("must not look up a key")),
                Err(PENDING)
            );
        }
        assert_eq!(credential(Some("1"), || None), Err(MISSING));
        assert_eq!(
            credential(Some("1"), || Some("fixture\nunsafe".into())),
            Err(MISSING)
        );
        let fake = credential(Some("1"), || Some("synthetic-fixture".into())).unwrap();
        assert!(fake.is_sensitive());
        assert!(!format!("{fake:?}").contains("synthetic-fixture"));
        for status in [401, 403] {
            assert_eq!(status_check(status), Err(REFUSED));
        }
        assert_eq!(status_check(429), Err(LIMIT));
        assert!(status_check(302).is_err());
    }

    #[test]
    fn seven_routes_are_bounded_and_authority_is_fixed() {
        let search = Search {
            q: "地图&gameId=99",
            page: 199,
            game: Some("1.21.1"),
            category: Some(77),
        };
        for (route, path) in [
            (Categories, "/v1/categories"),
            (search, "/v1/mods/search"),
            (Project(6), "/v1/mods/6"),
            (Files(6, 1), "/v1/mods/6/files"),
            (File(6, 7), "/v1/mods/6/files/7"),
            (DownloadUrl(6, 7), "/v1/mods/6/files/7/download-url"),
            (Fingerprints(&[42]), "/v1/fingerprints/432"),
        ] {
            let (url, body) = route.request().unwrap();
            assert_eq!(
                url.origin().ascii_serialization(),
                "https://api.curseforge.com"
            );
            assert_eq!(url.path(), path);
            assert_eq!(body.is_some(), matches!(route, Fingerprints(_)));
        }
        let (url, _) = search.request().unwrap();
        let args = url
            .query_pairs()
            .collect::<std::collections::HashMap<_, _>>();
        assert_eq!(args["gameId"], "432");
        assert_eq!(args["searchFilter"], "地图&gameId=99");
        assert_eq!(args["index"], "9950");
        assert_eq!(args["categoryId"], "77");
        assert_eq!(Categories.request().unwrap().0.query(), Some("gameId=432"));
        assert_eq!(
            Fingerprints(&[42]).request().unwrap().1,
            Some(json!({"fingerprints":[42]}))
        );
        for invalid in [
            Project(0),
            File(3, 0),
            Files(1, 200),
            Files(1, usize::MAX),
            Fingerprints(&[]),
        ] {
            assert!(invalid.request().is_err());
        }
    }

    #[test]
    fn categories_and_projects_come_from_the_provider() {
        let category = json!({"gameId":432,"id":77,"name":"动态分类","isClass":true});
        let source = Categories.parse(&json!({"data":[category]})).unwrap();
        assert_eq!(source[0]["name"], "动态分类");
        let project = json!({"id":6,"gameId":432,"name":"样例","categories":[category],
            "authors":[{"name":"One"},{"name":"Two"}],"allowModDistribution":false});
        let direct = Project(6).parse(&json!({"data":project})).unwrap();
        assert_eq!(direct["author"], "One、Two");
        assert!(direct["note"].as_str().unwrap().contains(RESTRICTED));
        assert!(Project(7).parse(&json!({"data":project})).is_err());
        let response = json!({"data":[project],"pagination":{"resultCount":1,"totalCount":51,"pageSize":50,"index":50}});
        let query = Search {
            q: "",
            page: 1,
            game: None,
            category: None,
        };
        let found = query.parse(&response).unwrap();
        assert_eq!(found["rows"][0], direct);
        assert_eq!(found["more"], false);
    }

    #[test]
    fn files_and_fingerprints_are_bound_without_exporting_urls() {
        let entry = json!({"id":7,"modId":6,"gameId":432,"gameVersions":["26.2","Fabric"],"fileFingerprint":42,
            "downloadUrl":"https://example.invalid/file","dependencies":[{"modId":4,"relationType":3}]});
        let mut response = json!({"data":[entry],"pagination":{"index":0,"resultCount":1,"pageSize":50,"totalCount":1}});
        let files = Files(6, 0).parse(&response).unwrap();
        let direct = File(6, 7).parse(&json!({"data":entry})).unwrap();
        assert_eq!(files["rows"][0], direct);
        assert_eq!(direct["deps"][0]["relation"], 3);
        assert!(!direct.to_string().contains("example.invalid"));
        assert!(File(9, 7).parse(&json!({"data":entry})).is_err());
        response["pagination"]["index"] = json!(50);
        assert!(Files(6, 0).parse(&response).is_err());
        let matches = json!({"data":{"exactMatches":[{"id":6,"file":entry}]}});
        assert_eq!(Fingerprints(&[42]).parse(&matches).unwrap()[0], direct);
        assert!(Fingerprints(&[43]).parse(&matches).is_err());
        let link = DownloadUrl(6, 7);
        assert_eq!(link.parse(&json!({"data":null})), Err(UNAVAILABLE));
        assert_eq!(
            link.parse(&json!({"data":"http://example.invalid"})),
            Err(UNAVAILABLE)
        );
        assert_eq!(
            link.parse(&json!({"data":"https://example.invalid/file"})),
            Ok(json!({"provided":true}))
        );
    }
}
