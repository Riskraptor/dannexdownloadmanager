//! Subtitle languages: DDM's codes (ISO 639-1, lowercase; "pt-br", "pt-pt", "zh-cn" and "zh-tw"
//! where providers tell them apart), the providers' own, the interface's language mapped to one,
//! and the order they are wanted in.

/// Code, ISO 639-2/T (Gestdown's), English name, the language's own name.
const TABLE: &[(&str, &str, &str, &str)] = &[
    ("en", "eng", "English", "English"),
    ("es", "spa", "Spanish", "Español"),
    ("fr", "fra", "French", "Français"),
    ("de", "deu", "German", "Deutsch"),
    ("it", "ita", "Italian", "Italiano"),
    (
        "pt-br",
        "por",
        "Portuguese (Brazilian)",
        "Português (Brasil)",
    ),
    ("pt-pt", "por", "Portuguese", "Português"),
    ("nl", "nld", "Dutch", "Nederlands"),
    ("pl", "pol", "Polish", "Polski"),
    ("ru", "rus", "Russian", "Русский"),
    ("uk", "ukr", "Ukrainian", "Українська"),
    ("ar", "ara", "Arabic", "العربية"),
    ("fa", "fas", "Persian", "فارسی"),
    ("he", "heb", "Hebrew", "עברית"),
    ("tr", "tur", "Turkish", "Türkçe"),
    ("el", "ell", "Greek", "Ελληνικά"),
    ("cs", "ces", "Czech", "Čeština"),
    ("sk", "slk", "Slovak", "Slovenčina"),
    ("hu", "hun", "Hungarian", "Magyar"),
    ("ro", "ron", "Romanian", "Română"),
    ("bg", "bul", "Bulgarian", "Български"),
    ("hr", "hrv", "Croatian", "Hrvatski"),
    ("sr", "srp", "Serbian", "Srpski"),
    ("sl", "slv", "Slovenian", "Slovenščina"),
    ("bs", "bos", "Bosnian", "Bosanski"),
    ("mk", "mkd", "Macedonian", "Македонски"),
    ("sq", "sqi", "Albanian", "Shqip"),
    ("sv", "swe", "Swedish", "Svenska"),
    ("da", "dan", "Danish", "Dansk"),
    ("no", "nor", "Norwegian", "Norsk"),
    ("fi", "fin", "Finnish", "Suomi"),
    ("et", "est", "Estonian", "Eesti"),
    ("lv", "lav", "Latvian", "Latviešu"),
    ("lt", "lit", "Lithuanian", "Lietuvių"),
    ("is", "isl", "Icelandic", "Íslenska"),
    ("zh-cn", "zho", "Chinese (Simplified)", "简体中文"),
    ("zh-tw", "zho", "Chinese (Traditional)", "繁體中文"),
    ("ja", "jpn", "Japanese", "日本語"),
    ("ko", "kor", "Korean", "한국어"),
    ("vi", "vie", "Vietnamese", "Tiếng Việt"),
    ("th", "tha", "Thai", "ไทย"),
    ("id", "ind", "Indonesian", "Bahasa Indonesia"),
    ("ms", "msa", "Malay", "Bahasa Melayu"),
    ("hi", "hin", "Hindi", "हिन्दी"),
    ("bn", "ben", "Bengali", "বাংলা"),
    ("ta", "tam", "Tamil", "தமிழ்"),
    ("te", "tel", "Telugu", "తెలుగు"),
    ("ml", "mal", "Malayalam", "മലയാളം"),
    ("ur", "urd", "Urdu", "اردو"),
    ("ca", "cat", "Catalan", "Català"),
    ("eu", "eus", "Basque", "Euskara"),
    ("gl", "glg", "Galician", "Galego"),
    ("ka", "kat", "Georgian", "ქართული"),
    ("hy", "hye", "Armenian", "Հայերեն"),
    ("az", "aze", "Azerbaijani", "Azərbaycan"),
    ("kk", "kaz", "Kazakh", "Қазақ"),
    ("sw", "swa", "Swahili", "Kiswahili"),
    ("tl", "tgl", "Tagalog", "Tagalog"),
];

/// ISO 639-2/B codes that differ from the /T ones (providers use either).
const BIBLIOGRAPHIC: &[(&str, &str)] = &[
    ("fre", "fr"),
    ("ger", "de"),
    ("dut", "nl"),
    ("per", "fa"),
    ("gre", "el"),
    ("cze", "cs"),
    ("slo", "sk"),
    ("rum", "ro"),
    ("mac", "mk"),
    ("alb", "sq"),
    ("ice", "is"),
    ("chi", "zh-cn"),
    ("may", "ms"),
    ("baq", "eu"),
    ("geo", "ka"),
    ("arm", "hy"),
    ("pob", "pt-br"),
];

/// Every language offered, in the picker's order.
pub fn all() -> impl Iterator<Item = &'static str> {
    TABLE.iter().map(|r| r.0)
}

/// The language's own name ("Deutsch"), or its code when it has none here.
pub fn native(code: &str) -> &str {
    TABLE.iter().find(|r| r.0 == code).map_or(code, |r| r.3)
}

/// Its English name ("German").
pub fn english(code: &str) -> Option<&'static str> {
    TABLE.iter().find(|r| r.0 == code).map(|r| r.2)
}

/// Its ISO 639-2/T code ("deu").
pub fn alpha3(code: &str) -> Option<&'static str> {
    TABLE.iter().find(|r| r.0 == code).map(|r| r.1)
}

/// The language without its country ("pt-br" → "pt").
pub fn primary(code: &str) -> &str {
    code.split(['-', '_']).next().unwrap_or(code)
}

/// The interface's language (craft-i18n's code: "de", "pt-br", "zh-hans", "sr-latn") as a
/// subtitle language.
pub fn from_ui(code: &str) -> String {
    let code = code.to_ascii_lowercase();
    match code.as_str() {
        "zh-hans" | "zh-cn" | "zh-sg" | "zh" => "zh-cn".into(),
        "zh-hant" | "zh-tw" | "zh-hk" => "zh-tw".into(),
        "pt-br" => "pt-br".into(),
        "pt" | "pt-pt" => "pt-pt".into(),
        "nb" | "nn" => "no".into(),
        "fil" => "tl".into(),
        "iw" => "he".into(),
        _ => primary(&code).to_owned(),
    }
}

/// A provider's language tag ("pt-BR", "por", "pob", "English", "chi") as one of DDM's codes.
/// None when it names none.
pub fn normalize(tag: &str) -> Option<String> {
    let t = tag.trim().to_ascii_lowercase().replace('_', "-");
    if t.is_empty() {
        return None;
    }
    match t.as_str() {
        "pt-br" | "pb" | "pob" | "portuguese (brazilian)" | "brazilian" => {
            return Some("pt-br".into());
        }
        "pt" | "pt-pt" | "por" => return Some("pt-pt".into()),
        "zh" | "zh-cn" | "zh-hans" | "zho" | "chinese" | "chinese (simplified)" => {
            return Some("zh-cn".into());
        }
        "zh-tw" | "zh-hant" | "zht" | "chinese (traditional)" => return Some("zh-tw".into()),
        _ => {}
    }
    if let Some((_, code)) = BIBLIOGRAPHIC.iter().find(|(b, _)| *b == t) {
        return Some((*code).to_owned());
    }
    if let Some(r) = TABLE
        .iter()
        .find(|r| r.0 == t || r.1 == t || r.2.eq_ignore_ascii_case(&t))
    {
        return Some(r.0.to_owned());
    }
    // An English name with a note ("English (Forced)"), or a code with a region ("es-mx").
    let head = t.split([' ', '(']).next().unwrap_or_default();
    if let Some(r) = TABLE.iter().find(|r| r.2.eq_ignore_ascii_case(head)) {
        return Some(r.0.to_owned());
    }
    let p = primary(&t);
    (p.len() == 2 && p.bytes().all(|b| b.is_ascii_lowercase())).then(|| p.to_owned())
}

/// The tag written in a subtitle file's name ("pt-BR", "zh-CN", "en"): players and
/// `mdm_torrent::media::subtitle_language` read its language from it.
pub fn file_tag(code: &str) -> String {
    match code.split_once('-') {
        Some((lang, region)) => format!("{lang}-{}", region.to_ascii_uppercase()),
        None => code.to_owned(),
    }
}

/// The languages wanted, the most wanted first: the interface's, then those picked before (the
/// latest first), then English; at most four.
pub fn wanted(ui: &str, picked: &[String]) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    let first = from_ui(ui);
    for code in std::iter::once(first.as_str())
        .chain(picked.iter().map(String::as_str))
        .chain(std::iter::once("en"))
    {
        let code = normalize(code).unwrap_or_else(|| code.to_owned());
        if !code.is_empty() && !v.contains(&code) {
            v.push(code);
        }
    }
    v.truncate(4);
    v
}

/// A hint for guessing a legacy encoding: the top-level domain of the language's country
/// (chardetng's own hint).
pub fn tld(code: &str) -> &str {
    match code {
        "ar" => "sa",
        "fa" => "ir",
        "ur" => "pk",
        "he" => "il",
        "uk" => "ua",
        "el" => "gr",
        "cs" => "cz",
        "sr" => "rs",
        "sl" => "si",
        "bs" => "ba",
        "et" => "ee",
        "sv" => "se",
        "da" => "dk",
        "ja" => "jp",
        "ko" => "kr",
        "vi" => "vn",
        "zh-cn" => "cn",
        "zh-tw" => "tw",
        "pt-br" => "br",
        "pt-pt" => "pt",
        "kk" => "kz",
        "ka" => "ge",
        "hy" => "am",
        "en" => "com",
        other => primary(other),
    }
}
