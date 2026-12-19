-- A track's language by its own name ("English", "Deutsch"), from the code the file gives (two
-- letters, three, or with a country after). One not listed keeps its code.

local L = {}

local NAMES = {
    { "English", "en", "eng" }, { "Français", "fr", "fre", "fra" }, { "Deutsch", "de", "ger", "deu" },
    { "Español", "es", "spa" }, { "Português", "pt", "por" }, { "Italiano", "it", "ita" },
    { "Nederlands", "nl", "dut", "nld" }, { "Русский", "ru", "rus" }, { "Українська", "uk", "ukr" },
    { "العربية", "ar", "ara" }, { "עברית", "he", "iw", "heb" }, { "فارسی", "fa", "per", "fas" },
    { "Türkçe", "tr", "tur" }, { "中文", "zh", "chi", "zho" }, { "日本語", "ja", "jpn" }, { "한국어", "ko", "kor" },
    { "हिन्दी", "hi", "hin" }, { "বাংলা", "bn", "ben" }, { "தமிழ்", "ta", "tam" }, { "తెలుగు", "te", "tel" },
    { "മലയാളം", "ml", "mal" }, { "ಕನ್ನಡ", "kn", "kan" }, { "मराठी", "mr", "mar" }, { "ਪੰਜਾਬੀ", "pa", "pan" },
    { "اردو", "ur", "urd" }, { "Bahasa Indonesia", "id", "ind" }, { "Bahasa Melayu", "ms", "may", "msa" },
    { "Filipino", "tl", "fil", "tgl" }, { "Tiếng Việt", "vi", "vie" }, { "ไทย", "th", "tha" },
    { "Polski", "pl", "pol" }, { "Čeština", "cs", "cze", "ces" }, { "Slovenčina", "sk", "slo", "slk" },
    { "Slovenščina", "sl", "slv" }, { "Hrvatski", "hr", "hrv" }, { "Српски", "sr", "srp" },
    { "Bosanski", "bs", "bos" }, { "Македонски", "mk", "mac", "mkd" }, { "Български", "bg", "bul" },
    { "Română", "ro", "rum", "ron" }, { "Magyar", "hu", "hun" }, { "Ελληνικά", "el", "gre", "ell" },
    { "Svenska", "sv", "swe" }, { "Norsk", "no", "nb", "nn", "nor", "nob", "nno" }, { "Dansk", "da", "dan" },
    { "Suomi", "fi", "fin" }, { "Íslenska", "is", "ice", "isl" }, { "Eesti", "et", "est" },
    { "Latviešu", "lv", "lav" }, { "Lietuvių", "lt", "lit" }, { "Català", "ca", "cat" }, { "Galego", "gl", "glg" },
    { "Euskara", "eu", "baq", "eus" }, { "Kiswahili", "sw", "swa" }, { "Afrikaans", "af", "afr" },
    { "አማርኛ", "am", "amh" }, { "Hausa", "ha", "hau" }, { "Yorùbá", "yo", "yor" }, { "isiZulu", "zu", "zul" },
    { "Shqip", "sq", "alb", "sqi" }, { "Հայերեն", "hy", "arm", "hye" }, { "ქართული", "ka", "geo", "kat" },
    { "Azərbaycan", "az", "aze" }, { "Қазақ", "kk", "kaz" }, { "O‘zbek", "uz", "uzb" }, { "සිංහල", "si", "sin" },
    { "नेपाली", "ne", "nep" }, { "Latina", "la", "lat" },
}
local BY_CODE = {}
for _, n in ipairs(NAMES) do
    for i = 2, #n do BY_CODE[n[i]] = n[1] end
end
-- Countries that make it another written or spoken one.
local PLACES = { br = "Brasil", pt = "Portugal", ["419"] = "Latinoamérica", mx = "México", es = "España",
    tw = "繁體", hk = "繁體", hant = "繁體", cn = "简体", hans = "简体", us = "US", gb = "UK", ca = "Canada" }

-- `code`'s name; nil when nothing says which ("und"), the code itself when it isn't known.
function L.name(code)
    if not code or code == "" then return nil end
    local parts = {}
    for part in tostring(code):lower():gmatch("[^-_]+") do parts[#parts + 1] = part end
    local first = parts[1]
    if not first or first == "und" or first == "unk" or first == "mis" or first == "zxx" then return nil end
    local name = BY_CODE[first]
    if not name then return #first <= 3 and first:upper() or code end
    local place = parts[2] and PLACES[parts[2]]
    return place and (name .. " (" .. place .. ")") or name
end

return L
