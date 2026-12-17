use super::{HttpClient, Policy, Redirects, Url, mirror::Sources, svg::drawable};
use product::ClientPlatform;
use std::{
    collections::HashMap,
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::{sync::Mutex, task::spawn_blocking};

pub(super) const CODES: [&str; 25] = [
    "HK", "TW", "MO", "JP", "KR", "SG", "US", "CA", "GB", "FR", "DE", "NL", "RU", "TR", "ID", "IN",
    "TH", "VN", "MY", "PH", "AU", "AR", "BR", "AE", "CN",
];
const LIMIT: usize = 16 * 1024;
const HOSTS: [&str; 5] = [
    "cdn.jsdmirror.com",
    "fastly.jsdelivr.net",
    "testingcf.jsdelivr.net",
    "gcore.jsdelivr.net",
    "cdn.jsdelivr.net",
];

pub(super) fn urls(code: &str) -> Vec<Url> {
    let file = format!("flags/{}.svg", code.to_ascii_lowercase());
    HOSTS
        .iter()
        .map(|host| format!("https://{host}/gh/HatScripts/circle-flags@2.9.0/{file}"))
        .chain(std::iter::once(format!(
            "https://raw.githubusercontent.com/HatScripts/circle-flags/v2.9.0/{file}"
        )))
        .filter_map(|address| Url::parse(&address).ok())
        .collect()
}

fn valid(path: &Path) -> bool {
    let mut data = Vec::new();
    path.is_file()
        && fs::File::open(path)
            .and_then(|file| file.take(LIMIT as u64 + 1).read_to_end(&mut data))
            .is_ok()
        && drawable(&data, LIMIT)
}

pub struct FlagCache {
    dir: PathBuf,
    sources: Sources,
    locks: [Mutex<()>; CODES.len()],
}

impl FlagCache {
    pub fn new(dir: PathBuf, client: HttpClient) -> Self {
        let platform = if cfg!(target_os = "windows") {
            ClientPlatform::Windows
        } else if cfg!(target_os = "macos") {
            ClientPlatform::MacOs
        } else if cfg!(target_os = "android") {
            ClientPlatform::Android
        } else if cfg!(target_os = "ios") {
            ClientPlatform::Ios
        } else {
            ClientPlatform::Linux
        };
        let sources = Sources::new(
            client,
            Policy {
                user_agent: product::config_user_agent(platform),
                timeout: Duration::from_secs(10),
                max_body: LIMIT,
                redirects: Redirects::HttpOnly,
                headers: vec![],
                scrub: vec![],
            },
        );
        Self {
            dir,
            sources,
            locks: std::array::from_fn(|_| Mutex::new(())),
        }
    }

    fn path(&self, code: &str) -> PathBuf {
        self.dir.join(format!("{}.svg", code.to_ascii_lowercase()))
    }

    pub fn cached(&self) -> HashMap<String, PathBuf> {
        CODES
            .into_iter()
            .filter_map(|code| {
                let path = self.path(code);
                valid(&path).then(|| (code.to_owned(), path))
            })
            .collect()
    }

    pub async fn get(&self, code: &str) -> Option<PathBuf> {
        let index = CODES.iter().position(|item| *item == code)?;
        let _guard = self.locks[index].lock().await;
        let path = self.path(code);
        let check = path.clone();
        if spawn_blocking(move || valid(&check)).await.ok()? {
            return Some(path);
        }
        let body = self
            .sources
            .first_answer(&urls(code), async |reply| {
                drawable(&reply.body, LIMIT).then_some(reply.body)
            })
            .await?;
        let dir = self.dir.clone();
        spawn_blocking(move || {
            fs::create_dir_all(&dir).ok()?;
            let mut file = tempfile::NamedTempFile::new_in(dir).ok()?;
            file.write_all(&body).ok()?;
            file.persist(&path).ok()?;
            Some(path)
        })
        .await
        .ok()?
    }
}
