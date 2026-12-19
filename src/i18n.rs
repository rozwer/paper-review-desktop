use axum::http::HeaderMap;
use std::{collections::HashMap, ops::Index, sync::LazyLock};

type Messages = HashMap<String, String>;
static CATALOG: LazyLock<HashMap<String, Messages>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("messages.json")).expect("invalid messages.json")
});

#[derive(Clone, Copy)]
pub struct Locale(pub &'static str);

impl Index<&str> for Locale {
    type Output = str;
    fn index(&self, key: &str) -> &str {
        &CATALOG[self.0][key]
    }
}

impl Locale {
    fn parse(tag: &str) -> Option<Self> {
        let tag = tag.trim().to_ascii_lowercase().replace('_', "-");
        let mut parts = tag.split(['-', '.']);
        Some(Self(match parts.next()? {
            "ja" => "ja",
            "en" => "en",
            "zh" if matches!(parts.next(), Some("hant" | "tw" | "mo" | "hk")) => "zh-Hant",
            "zh" => "zh-Hans",
            _ => return None,
        }))
    }
    pub fn system() -> Self {
        ["PAPER_REVIEW_LANG", "LC_ALL", "LC_MESSAGES", "LANG"]
            .iter()
            .find_map(|name| std::env::var(name).ok().and_then(|s| Self::parse(&s)))
            .unwrap_or(Self("ja"))
    }
    pub fn request(headers: &HeaderMap, query: &str) -> Self {
        let get = |k: &str| headers.get(k).and_then(|s| s.to_str().ok()).unwrap_or("");
        Self::parse(get("x-paper-language"))
            .or_else(|| {
                url::form_urlencoded::parse(query.as_bytes())
                    .find(|(k, _)| k == "lang")
                    .and_then(|(_, v)| Self::parse(&v))
            })
            .or_else(|| {
                get("cookie").split(';').find_map(|s| {
                    s.trim()
                        .strip_prefix("paper_review_lang=")
                        .and_then(Self::parse)
                })
            })
            .or_else(|| {
                get("accept-language")
                    .split(',')
                    .filter_map(|item| {
                        let (tag, q) = item.split_once(';').unwrap_or((item, "q=1"));
                        let weight = q.trim().strip_prefix("q=")?.parse::<f32>().ok()?;
                        (weight > 0.)
                            .then(|| Self::parse(tag).map(|l| (weight, l)))
                            .flatten()
                    })
                    .reduce(|a, b| if b.0 > a.0 { b } else { a })
                    .map(|(_, lang)| lang)
            })
            .unwrap_or_else(Self::system)
    }
    pub fn html(self, template: &str) -> String {
        let mut page = String::with_capacity(template.len());
        let mut rest = template;
        while let Some((left, tail)) = rest.split_once("{{") {
            let (key, right) = tail.split_once("}}").expect("unclosed message key");
            page.push_str(left);
            page.push_str(if key == "lang" { self.0 } else { &self[key] });
            rest = right;
        }
        page.push_str(rest);
        let json = serde_json::to_string(&CATALOG[self.0])
            .unwrap()
            .replace('<', "\\u003c");
        page.replace("/* messages */ null", &json)
    }
    pub fn error(self, message: &str) -> String {
        if self.0 == "ja" {
            return message.into();
        }
        if let Some((key, _)) = CATALOG["ja"].iter().find(|(_, ja)| *ja == message) {
            return self[key].into();
        }
        let key = match message {
            "Tailscaleに接続してください" | "Tailscaleにログインしてください" => {
                "tsConnect"
            }
            "送信タイムアウト" => "tsSend",
            "Funnelは使えません" => "tsServe",
            "原稿を選択してください" => "inputType",
            "元ファイルがありません" | "元ファイルを選択してください" => {
                "inputSource"
            }
            "変換ソフトが見つかりません。作成済みのPDFからも開けます。" => {
                "convert"
            }
            "指摘が変更されました。選び直してください。" => "chooseAgain",
            "別の画面で変更されました" => "conflict",
            "原稿が更新されました" | "PDF changed" => "wrongVersion",
            "共有するコメントがありません" => "needComments",
            "本文を入力してください" => "needText",
            s if s.contains("引用を一意") => "ambiguous",
            s if s.ends_with("が必要です") => "invalidSuggestion",
            s if s.to_lowercase().contains("pdf") => "invalidPdf",
            _ => "failed",
        };
        self[key].into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_language_overrides_browser_and_cookie() {
        let mut headers = HeaderMap::new();
        headers.insert(
            "accept-language",
            "fr,zh-HK;q=0.9,en;q=0.5".parse().unwrap(),
        );
        assert_eq!(Locale::request(&headers, "").0, "zh-Hant");
        headers.insert("cookie", "paper_review_lang=en".parse().unwrap());
        assert_eq!(Locale::request(&headers, "").0, "en");
        assert_eq!(Locale::request(&headers, "lang=zh-CN").0, "zh-Hans");
        headers.insert("x-paper-language", "ja".parse().unwrap());
        assert_eq!(Locale::request(&headers, "lang=zh-CN").0, "ja");
    }

    #[test]
    fn every_language_renders_the_same_controls() {
        for code in ["ja", "en", "zh-Hans", "zh-Hant"] {
            let locale = Locale(code);
            let page = locale.html(include_str!("index.html"));
            assert!(!page.contains("{{"));
            assert!(page.contains(&format!("lang=\"{code}\"")));
            for key in CATALOG["ja"].keys() {
                assert!(!locale[key].is_empty(), "{code} {key}");
            }
        }
    }
}
