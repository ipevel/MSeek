use crate::{BackupEntry, BackupError, Snapshot, snapshot::LIMIT};
pub use crate::{BackupProvider, ICloudLibrary};
use std::{
    collections::HashMap,
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use uuid::Uuid;

pub(crate) fn filename() -> String {
    format!("mseek-backup-{}.json", Uuid::new_v4().simple())
}
pub(crate) fn owned(name: &str) -> bool {
    name.strip_prefix("mseek-backup-")
        .and_then(|name| name.strip_suffix(".json"))
        .is_some_and(|id| id.len() == 32 && id.bytes().all(|byte| byte.is_ascii_hexdigit()))
}
pub(crate) fn newest(entries: &mut [BackupEntry]) {
    entries.sort_by(|left, right| right.info.created_at.total_cmp(&left.info.created_at))
}
fn storage(error: io::Error) -> BackupError {
    match error.kind() {
        io::ErrorKind::NotFound => BackupError::NotFound,
        _ => BackupError::Storage(error.kind().to_string()),
    }
}
pub fn read_file(path: &Path) -> Result<Snapshot, BackupError> {
    if !fs::symlink_metadata(path).map_err(storage)?.is_file() {
        return Err(BackupError::NotFound);
    }
    let mut data = Vec::new();
    fs::File::open(path)
        .map_err(storage)?
        .take(LIMIT as u64 + 1)
        .read_to_end(&mut data)
        .map_err(storage)?;
    Snapshot::decode(&data)
}
pub fn write_file(path: &Path, data: &[u8]) -> Result<(), BackupError> {
    let dir = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut temp = tempfile::NamedTempFile::new_in(dir).map_err(storage)?;
    temp.write_all(data).map_err(storage)?;
    temp.as_file().sync_all().map_err(storage)?;
    temp.persist(path).map_err(|error| storage(error.error))?;
    Ok(())
}
pub(crate) async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, BackupError> + Send + 'static,
) -> Result<T, BackupError> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|_| BackupError::Cancelled)?
}
pub struct DirectoryProvider {
    dir: PathBuf,
}
impl DirectoryProvider {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }
    fn path(&self, id: &str) -> Result<PathBuf, BackupError> {
        owned(id)
            .then(|| self.dir.join(id))
            .ok_or(BackupError::NotFound)
    }
}
#[async_trait::async_trait]
impl BackupProvider for DirectoryProvider {
    fn kind(&self) -> &str {
        "directory"
    }
    async fn sign_in(&self) -> Result<String, BackupError> {
        let dir = self.dir.clone();
        blocking(move || {
            fs::create_dir_all(&dir).map_err(storage)?;
            Ok(dir.display().to_string())
        })
        .await
    }
    async fn sign_out(&self) -> Result<(), BackupError> {
        Ok(())
    }
    async fn account(&self) -> Option<String> {
        Some(self.dir.display().to_string())
    }
    async fn upload(&self, snapshot: &Snapshot) -> Result<BackupEntry, BackupError> {
        self.sign_in().await?;
        let id = filename();
        let path = self.path(&id)?;
        let data = snapshot.encode();
        let size = data.len() as u64;
        blocking(move || write_file(&path, &data)).await?;
        Ok(BackupEntry {
            id,
            info: snapshot.info(),
            size,
        })
    }
    async fn list(&self) -> Result<Vec<BackupEntry>, BackupError> {
        let dir = self.dir.clone();
        blocking(move || {
            let mut entries = Vec::new();
            let files = match fs::read_dir(dir) {
                Ok(files) => files,
                Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(entries),
                Err(error) => return Err(storage(error)),
            };
            for file in files {
                let file = file.map_err(storage)?;
                let Some(id) = file
                    .file_name()
                    .to_str()
                    .map(str::to_owned)
                    .filter(|name| owned(name))
                else {
                    continue;
                };
                if let Ok(snapshot) = read_file(&file.path()) {
                    entries.push(BackupEntry {
                        id,
                        info: snapshot.info(),
                        size: file.metadata().map_err(storage)?.len(),
                    })
                }
            }
            newest(&mut entries);
            Ok(entries)
        })
        .await
    }
    async fn download(&self, id: &str) -> Result<Snapshot, BackupError> {
        let path = self.path(id)?;
        blocking(move || read_file(&path)).await
    }
    async fn delete(&self, id: &str) -> Result<(), BackupError> {
        let path = self.path(id)?;
        blocking(move || match fs::remove_file(path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(storage(error)),
            _ => Ok(()),
        })
        .await
    }
}

#[derive(Default)]
struct Memory {
    signed_out: bool,
    files: HashMap<String, (BackupEntry, Vec<u8>)>,
}
pub struct MemoryProvider {
    account: String,
    state: Mutex<Memory>,
}
impl MemoryProvider {
    pub fn new(account: String) -> Self {
        Self {
            account,
            state: Mutex::default(),
        }
    }
    fn connected(&self) -> Result<std::sync::MutexGuard<'_, Memory>, BackupError> {
        let state = self.state.lock().unwrap();
        if state.signed_out {
            Err(BackupError::NotSignedIn)
        } else {
            Ok(state)
        }
    }
}
#[async_trait::async_trait]
impl BackupProvider for MemoryProvider {
    fn kind(&self) -> &str {
        "memory"
    }
    async fn sign_in(&self) -> Result<String, BackupError> {
        self.state.lock().unwrap().signed_out = false;
        Ok(self.account.clone())
    }
    async fn sign_out(&self) -> Result<(), BackupError> {
        self.state.lock().unwrap().signed_out = true;
        Ok(())
    }
    async fn account(&self) -> Option<String> {
        self.connected().ok().map(|_| self.account.clone())
    }
    async fn upload(&self, snapshot: &Snapshot) -> Result<BackupEntry, BackupError> {
        let data = snapshot.encode();
        let entry = BackupEntry {
            id: filename(),
            info: snapshot.info(),
            size: data.len() as u64,
        };
        self.connected()?
            .files
            .insert(entry.id.clone(), (entry.clone(), data));
        Ok(entry)
    }
    async fn list(&self) -> Result<Vec<BackupEntry>, BackupError> {
        let mut entries: Vec<_> = self
            .connected()?
            .files
            .values()
            .map(|(entry, _)| entry.clone())
            .collect();
        newest(&mut entries);
        Ok(entries)
    }
    async fn download(&self, id: &str) -> Result<Snapshot, BackupError> {
        Snapshot::decode(
            &self
                .connected()?
                .files
                .get(id)
                .ok_or(BackupError::NotFound)?
                .1,
        )
    }
    async fn delete(&self, id: &str) -> Result<(), BackupError> {
        self.connected()?.files.remove(id);
        Ok(())
    }
}

pub struct ICloudProvider {
    library: Arc<dyn ICloudLibrary>,
}
impl ICloudProvider {
    pub fn new(library: Arc<dyn ICloudLibrary>) -> Self {
        Self { library }
    }
}
#[async_trait::async_trait]
impl BackupProvider for ICloudProvider {
    fn kind(&self) -> &str {
        "icloud"
    }
    async fn sign_in(&self) -> Result<String, BackupError> {
        self.library
            .status()
            .await?
            .filter(|account| !account.is_empty())
            .ok_or(BackupError::NotSignedIn)
    }
    async fn sign_out(&self) -> Result<(), BackupError> {
        Ok(())
    }
    async fn account(&self) -> Option<String> {
        self.sign_in().await.ok()
    }
    async fn upload(&self, snapshot: &Snapshot) -> Result<BackupEntry, BackupError> {
        let data = snapshot.encode();
        let size = data.len() as u64;
        Ok(BackupEntry {
            id: self.library.save(data).await?,
            info: snapshot.info(),
            size,
        })
    }
    async fn list(&self) -> Result<Vec<BackupEntry>, BackupError> {
        let mut entries = self.library.list().await?;
        newest(&mut entries);
        Ok(entries)
    }
    async fn download(&self, id: &str) -> Result<Snapshot, BackupError> {
        Snapshot::decode(&self.library.download(id).await?)
    }
    async fn delete(&self, id: &str) -> Result<(), BackupError> {
        match self.library.delete(id).await {
            Err(BackupError::NotFound) => Ok(()),
            result => result,
        }
    }
}
