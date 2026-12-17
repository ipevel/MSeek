use fancy_regex::Regex;
use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex},
};

const OTHER: &str = "ZZ";
const KUALA_LUMPUR: (f64, f64) = (101.69, 3.139);

macro_rules! regions {
    ($(($code:literal, $place:expr, $pattern:literal)),+ $(,)?) => {
        pub const CODES: &[&str] = &[$($code,)+ OTHER];
        const PATTERNS: &[(&str, &str)] = &[$(($code, $pattern)),+];

        pub fn place(code: &str) -> Option<(f64, f64)> {
            match code {
                $($code => Some($place),)+
                _ => None,
            }
        }
    };
}

regions! {
    ("HK", (114.17, 22.32), r"🇭🇰|香港|港|(?i:hong ?kong)|(?<![A-Za-z])(?:HK|HKG)(?![A-Za-z])"),
    ("TW", (121.56, 25.03), r"🇹🇼|台湾|臺灣|台灣|台北|新北|彰化|(?i:taiwan|taipei)|(?<![A-Za-z])(?:TW|TWN)(?![A-Za-z])"),
    ("MO", (113.54, 22.19), r"🇲🇴|澳门|澳門|(?i:maca[ou])|(?<![A-Za-z])(?:MO|MAC)(?![A-Za-z])"),
    ("JP", (139.69, 35.69), r"🇯🇵|日本|东京|東京|大阪|埼玉|(?i:japan|tokyo|osaka)|(?<![A-Za-z])(?:JP|JPN)(?![A-Za-z])"),
    ("KR", (126.98, 37.57), r"🇰🇷|韩国|韓國|首尔|首爾|春川|(?i:korea|seoul)|(?<![A-Za-z])(?:KR|KOR)(?![A-Za-z])"),
    ("SG", (103.82, 1.35), r"🇸🇬|新加坡|狮城|獅城|(?i:singapore)|(?<![A-Za-z])(?:SG|SGP)(?![A-Za-z])"),
    ("US", (-118.24, 34.05), r"🇺🇸|美国|美國|洛杉矶|洛杉磯|圣何塞|聖何塞|硅谷|西雅图|西雅圖|纽约|紐約|芝加哥|达拉斯|達拉斯|(?i:united ?states|los ?angeles|san ?jose|silicon ?valley|seattle|new ?york|chicago|dallas)|(?<![A-Za-z])(?:US|USA)(?![A-Za-z])"),
    ("CA", (-79.38, 43.65), r"🇨🇦|加拿大|多伦多|多倫多|温哥华|溫哥華|蒙特利尔|(?i:canada|toronto|vancouver|montreal)|(?<![A-Za-z])(?:CA|CAN)(?![A-Za-z])"),
    ("GB", (-0.13, 51.51), r"🇬🇧|英国|英國|伦敦|倫敦|(?i:united ?kingdom|britain|london)|(?<![A-Za-z])(?:UK|GBR)(?![A-Za-z])"),
    ("FR", (2.35, 48.86), r"🇫🇷|法国|法國|巴黎|(?i:france|paris)|(?<![A-Za-z])(?:FR|FRA)(?![A-Za-z])"),
    ("DE", (8.68, 50.11), r"🇩🇪|德国|德國|法兰克福|法蘭克福|(?i:germany|frankfurt)|(?<![A-Za-z])(?:DE|DEU)(?![A-Za-z])"),
    ("NL", (4.9, 52.37), r"🇳🇱|荷兰|荷蘭|阿姆斯特丹|(?i:netherlands|holland|amsterdam)|(?<![A-Za-z])(?:NL|NLD)(?![A-Za-z])"),
    ("RU", (37.62, 55.76), r"🇷🇺|俄罗斯|俄羅斯|莫斯科|(?i:russia|moscow)|(?<![A-Za-z])(?:RU|RUS)(?![A-Za-z])"),
    ("TR", (28.98, 41.01), r"🇹🇷|土耳其|伊斯坦布尔|(?i:turkey|türkiye|istanbul)|(?<![A-Za-z])(?:TR|TUR)(?![A-Za-z])"),
    ("ID", (106.85, -6.21), r"🇮🇩|印尼|印度尼西亚|印度尼西亞|雅加达|雅加達|(?i:indonesia|jakarta)|(?<![A-Za-z])(?:ID|IDN)(?![A-Za-z])"),
    ("IN", (72.88, 19.08), r"🇮🇳|印度(?!尼)|孟买|孟買|(?i:india|mumbai)|(?<![A-Za-z])(?:IN|IND)(?![A-Za-z])"),
    ("TH", (100.5, 13.76), r"🇹🇭|泰国|泰國|曼谷|(?i:thailand|bangkok)|(?<![A-Za-z])(?:TH|THA)(?![A-Za-z])"),
    ("VN", (106.63, 10.82), r"🇻🇳|越南|胡志明|河内|河內|(?i:viet ?nam|hanoi)|(?<![A-Za-z])(?:VN|VNM)(?![A-Za-z])"),
    ("MY", KUALA_LUMPUR, r"🇲🇾|马来西亚|馬來西亞|吉隆坡|(?i:malaysia|kuala ?lumpur)|(?<![A-Za-z])(?:MY|MYS)(?![A-Za-z])"),
    ("PH", (120.98, 14.6), r"🇵🇭|菲律宾|菲律賓|马尼拉|馬尼拉|(?i:philippines|manila)|(?<![A-Za-z])(?:PH|PHL)(?![A-Za-z])"),
    ("AU", (151.21, -33.87), r"🇦🇺|澳大利亚|澳大利亞|澳洲|悉尼|墨尔本|墨爾本|(?i:australia|sydney|melbourne)|(?<![A-Za-z])(?:AU|AUS)(?![A-Za-z])"),
    ("AR", (-58.38, -34.6), r"🇦🇷|阿根廷|(?i:argentina)|(?<![A-Za-z])(?:AR|ARG)(?![A-Za-z])"),
    ("BR", (-46.63, -23.55), r"🇧🇷|巴西|圣保罗|聖保羅|(?i:brazil|s[aã]o ?paulo)|(?<![A-Za-z])(?:BR|BRA)(?![A-Za-z])"),
    ("AE", (55.27, 25.2), r"🇦🇪|阿联酋|阿聯酋|迪拜|杜拜|(?i:emirates|dubai)|(?<![A-Za-z])(?:AE|UAE)(?![A-Za-z])"),
    ("CN", (116.4, 39.9), r"🇨🇳|中国|中國|大陆|大陸|回国|回國|(?i:mainland ?china)|(?<![A-Za-z])CN(?![A-Za-z0-9])"),
}

static COMPILED: LazyLock<Vec<(&str, Regex)>> = LazyLock::new(|| {
    PATTERNS
        .iter()
        .map(|&(code, pattern)| {
            (
                code,
                Regex::new(pattern).expect("valid built-in region pattern"),
            )
        })
        .collect()
});

pub fn region_of(name: &str) -> &'static str {
    static CACHE: LazyLock<Mutex<HashMap<String, &'static str>>> = LazyLock::new(Default::default);
    let cache = || CACHE.lock().unwrap_or_else(|error| error.into_inner());
    if let Some(&code) = cache().get(name) {
        return code;
    }
    let code = classify(name);
    let mut entries = cache();
    if entries.len() >= 8192 {
        entries.clear();
    }
    entries.insert(name.into(), code);
    code
}

fn classify(name: &str) -> &'static str {
    COMPILED
        .iter()
        .find(|(_, pattern)| pattern.is_match(name).unwrap_or(false))
        .map_or(OTHER, |&(code, _)| code)
}

#[cfg(test)]
mod tests;
