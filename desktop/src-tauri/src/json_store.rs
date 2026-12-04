//! 원자적 JSON 파일 저장소 — 프로필·설정·SSH 접속이 함께 쓴다.
//!
//! 파일이 없으면 기본값, 깨진 파일은 덮어쓰지 않고 `.bak` 으로 복사한 뒤 오류, 저장은 tmp → rename.

use std::fs;
use std::io::Write;
use std::marker::PhantomData;
use std::path::PathBuf;

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::i18n::tr;

pub struct JsonStore<T> {
    path: PathBuf,
    _t: PhantomData<T>,
}

impl<T: Serialize + DeserializeOwned + Default> JsonStore<T> {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            _t: PhantomData,
        }
    }

    fn sibling(&self, suffix: &str) -> PathBuf {
        let mut name = self.path.file_name().unwrap_or_default().to_os_string();
        name.push(suffix);
        self.path.with_file_name(name)
    }

    /// 파일이 없으면 기본값. 깨진 파일은 덮어쓰지 않고 `.bak` 으로 복사해 둔 뒤 에러를 돌려준다.
    pub fn load(&self) -> Result<T, String> {
        let text = match fs::read_to_string(&self.path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(T::default()),
            Err(e) => {
                return Err(format!(
                    "{}: {e}",
                    tr("파일을 읽을 수 없습니다", "Cannot read file")
                ));
            }
        };
        serde_json::from_str(&text).map_err(|e| {
            let path = self.path.display();
            let backup = self.sibling(".bak");
            match fs::copy(&self.path, &backup) {
                Ok(_) => tr(
                    &format!(
                        "파일({path})을 읽을 수 없어 {} 으로 백업했습니다. 원본 파일을 옮기거나 지우면 빈 목록으로 새로 시작합니다: {e}",
                        backup.display()
                    ),
                    &format!(
                        "Cannot read {path}; backed it up to {}. Move or delete the original to start fresh: {e}",
                        backup.display()
                    ),
                ),
                Err(copy_err) => tr(
                    &format!(
                        "파일({path})을 읽을 수 없고 백업도 실패했습니다. 직접 복사해 둔 뒤 원본 파일을 옮기거나 지우면 새로 시작합니다: {e} / {copy_err}"
                    ),
                    &format!(
                        "Cannot read {path} and the backup failed. Copy it yourself, then move or delete the original to start fresh: {e} / {copy_err}"
                    ),
                ),
            }
        })
    }

    /// 임시 파일에 쓰고 rename — 저장 도중 죽어도 기존 내용이 깨지지 않는다.
    pub fn save(&self, value: &T) -> Result<(), String> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(|e| {
                format!(
                    "{}: {e}",
                    tr("설정 폴더 생성 실패", "Cannot create the settings folder")
                )
            })?;
        }
        let json = serde_json::to_string_pretty(value)
            .map_err(|e| format!("{}: {e}", tr("직렬화 실패", "Serialization failed")))?;
        let tmp = self.sibling(".tmp");
        let write = || -> std::io::Result<()> {
            let mut file = fs::File::create(&tmp)?;
            file.write_all(json.as_bytes())?;
            file.sync_all()?;
            fs::rename(&tmp, &self.path)
        };
        write().map_err(|e| format!("{}: {e}", tr("저장 실패", "Save failed")))
    }
}
