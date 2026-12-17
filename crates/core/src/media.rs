use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::{AppError, AttachmentId, Db, ReadScope, Result, Tx};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttachmentKind {
    Image,
    Pdf,
    Text,
    File,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AttachmentFormat {
    pub mime: &'static str,
    pub kind: AttachmentKind,
}

pub fn extension_of(name: &str) -> Option<String> {
    let dot = name.rfind('.')?;
    let extension = name.get(dot + 1..)?.to_lowercase();
    if extension.is_empty()
        || extension.len() > 10
        || !extension
            .chars()
            .all(|character| character.is_ascii_alphanumeric())
    {
        return None;
    }
    Some(extension)
}

pub fn attachment_format(file_name: &str) -> Option<AttachmentFormat> {
    let extension = extension_of(file_name)?;
    let (mime, kind) = match extension.as_str() {
        "png" => ("image/png", AttachmentKind::Image),
        "jpg" | "jpeg" => ("image/jpeg", AttachmentKind::Image),
        "gif" => ("image/gif", AttachmentKind::Image),
        "webp" => ("image/webp", AttachmentKind::Image),
        "avif" => ("image/avif", AttachmentKind::Image),
        "bmp" => ("image/bmp", AttachmentKind::Image),
        "ico" => ("image/x-icon", AttachmentKind::Image),
        "pdf" => ("application/pdf", AttachmentKind::Pdf),
        "txt" => ("text/plain", AttachmentKind::Text),
        "md" => ("text/markdown", AttachmentKind::Text),
        "json" => ("application/json", AttachmentKind::Text),
        "csv" => ("text/csv", AttachmentKind::Text),
        "log" => ("text/plain", AttachmentKind::Text),
        "yml" | "yaml" => ("text/yaml", AttachmentKind::Text),
        "toml" => ("text/toml", AttachmentKind::Text),
        "ini" | "env" => ("text/plain", AttachmentKind::Text),
        "xml" => ("text/xml", AttachmentKind::Text),
        "zip" => ("application/zip", AttachmentKind::File),
        "7z" => ("application/x-7z-compressed", AttachmentKind::File),
        "rar" => ("application/vnd.rar", AttachmentKind::File),
        "tar" => ("application/x-tar", AttachmentKind::File),
        "gz" => ("application/gzip", AttachmentKind::File),
        "doc" => ("application/msword", AttachmentKind::File),
        "docx" => (
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
            AttachmentKind::File,
        ),
        "xls" => ("application/vnd.ms-excel", AttachmentKind::File),
        "xlsx" => (
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            AttachmentKind::File,
        ),
        "ppt" => ("application/vnd.ms-powerpoint", AttachmentKind::File),
        "pptx" => (
            "application/vnd.openxmlformats-officedocument.presentationml.presentation",
            AttachmentKind::File,
        ),
        _ => return None,
    };
    Some(AttachmentFormat { mime, kind })
}

pub(crate) struct CreatedFile {
    path: PathBuf,
}

impl CreatedFile {
    fn new(path: PathBuf) -> Self {
        Self { path }
    }

    pub(crate) async fn remove(self) {
        match tokio::fs::remove_file(&self.path).await {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                tracing::warn!(
                    path = %self.path.display(),
                    %error,
                    "cannot remove an uncommitted attachment file"
                );
            }
        }
    }

    pub(crate) fn remove_sync(self) {
        match std::fs::remove_file(&self.path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                tracing::warn!(
                    path = %self.path.display(),
                    %error,
                    "cannot remove an uncommitted attachment file"
                );
            }
        }
    }
}

pub(crate) struct PendingFile {
    attachment_id: String,
    path: PathBuf,
}

impl PendingFile {
    fn new(attachment_id: String, path: PathBuf) -> Self {
        Self {
            attachment_id,
            path,
        }
    }

    pub(crate) fn attachment_id(&self) -> &str {
        &self.attachment_id
    }

    pub(crate) async fn remove(&self) -> bool {
        match tokio::fs::remove_file(&self.path).await {
            Ok(()) => true,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => true,
            Err(error) => {
                tracing::warn!(
                    attachment_id = %self.attachment_id,
                    path = %self.path.display(),
                    %error,
                    "attachment file deletion failed and stays pending"
                );
                false
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct MediaStore {
    root: PathBuf,
}

impl MediaStore {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    fn relative_path(id: &str, stored_name: &str) -> PathBuf {
        let prefix = id.get(..2).unwrap_or(id);
        Path::new(prefix).join(stored_name)
    }

    fn stored_path(&self, id: &str, stored_name: &str) -> PathBuf {
        self.root.join(Self::relative_path(id, stored_name))
    }

    pub(crate) async fn read(&self, id: &str, stored_name: &str) -> Result<Option<Vec<u8>>> {
        let path = self.stored_path(id, stored_name);
        match tokio::fs::read(&path).await {
            Ok(data) => Ok(Some(data)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    pub(crate) async fn exists(&self, id: &str, stored_name: &str) -> bool {
        tokio::fs::metadata(self.stored_path(id, stored_name))
            .await
            .is_ok()
    }

    pub(crate) async fn create(
        &self,
        tx: &mut Tx,
        id: &str,
        stored_name: &str,
        data: &[u8],
    ) -> Result<()> {
        let path = self.stored_path(id, stored_name);
        let result: Result<()> = async {
            if let Some(parent) = path.parent() {
                tokio::fs::create_dir_all(parent).await?;
            }
            tokio::fs::write(&path, data).await?;
            tokio::fs::OpenOptions::new()
                .write(true)
                .open(&path)
                .await?
                .sync_all()
                .await?;
            Ok(())
        }
        .await;
        if let Err(error) = result {
            match tokio::fs::remove_file(&path).await {
                Ok(()) => {}
                Err(remove_error) if remove_error.kind() == std::io::ErrorKind::NotFound => {}
                Err(remove_error) => {
                    tracing::warn!(
                        path = %path.display(),
                        error = %remove_error,
                        "cannot remove a partially written attachment file"
                    );
                }
            }
            return Err(error);
        }
        tx.record_created_file(CreatedFile::new(path));
        Ok(())
    }

    pub(crate) async fn schedule_delete(
        &self,
        tx: &mut Tx,
        id: &str,
        stored_name: &str,
    ) -> Result<()> {
        sqlx::query(
            "INSERT INTO pending_file_deletions (attachment_id, stored_name) VALUES (?, ?)
             ON CONFLICT(attachment_id) DO UPDATE SET stored_name = excluded.stored_name",
        )
        .bind(id)
        .bind(stored_name)
        .execute(&mut **tx)
        .await?;
        tx.record_pending_deletion(PendingFile::new(
            id.to_owned(),
            self.stored_path(id, stored_name),
        ));
        Ok(())
    }

    async fn complete_pending_deletions(&self, db: &Db) -> Result<()> {
        let rows: Vec<(String, String)> =
            sqlx::query_as("SELECT attachment_id, stored_name FROM pending_file_deletions")
                .fetch_all(db.pool())
                .await?;
        for (id, stored_name) in rows {
            let path = self.stored_path(&id, &stored_name);
            let removed = match tokio::fs::remove_file(&path).await {
                Ok(()) => true,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => true,
                Err(error) => {
                    tracing::warn!(
                        attachment_id = %id,
                        path = %path.display(),
                        %error,
                        "attachment file deletion failed and stays pending"
                    );
                    false
                }
            };
            if removed {
                sqlx::query("DELETE FROM pending_file_deletions WHERE attachment_id = ?")
                    .bind(&id)
                    .execute(db.pool())
                    .await?;
            }
        }
        Ok(())
    }

    pub async fn recover_at_startup(&self, db: &Db) -> Result<()> {
        self.complete_pending_deletions(db).await?;
        let rows: Vec<(String, String)> =
            sqlx::query_as("SELECT id, stored_name FROM task_attachments")
                .fetch_all(db.pool())
                .await?;
        let referenced: HashSet<PathBuf> = rows
            .into_iter()
            .map(|(id, stored_name)| Self::relative_path(&id, &stored_name))
            .collect();
        let mut directories = match tokio::fs::read_dir(&self.root).await {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(error.into()),
        };
        while let Some(directory) = directories.next_entry().await? {
            if !directory.file_type().await?.is_dir() {
                continue;
            }
            let directory_name = directory.file_name();
            let mut files = tokio::fs::read_dir(directory.path()).await?;
            while let Some(file) = files.next_entry().await? {
                if !file.file_type().await?.is_file() {
                    continue;
                }
                let relative = PathBuf::from(&directory_name).join(file.file_name());
                if referenced.contains(&relative) {
                    continue;
                }
                let path = file.path();
                match tokio::fs::remove_file(&path).await {
                    Ok(()) => {}
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                    Err(error) => {
                        tracing::warn!(
                            path = %path.display(),
                            %error,
                            "cannot remove an unreferenced attachment file"
                        );
                    }
                }
            }
        }
        self.complete_pending_deletions(db).await?;
        Ok(())
    }
}

impl AsRef<Path> for MediaStore {
    fn as_ref(&self) -> &Path {
        &self.root
    }
}

#[derive(Debug)]
pub struct AttachmentContents {
    pub file_name: String,
    pub data: Vec<u8>,
}

pub async fn read_attachment_file(
    db: &Db,
    media_dir: &Path,
    id: &AttachmentId,
    scope: &ReadScope,
) -> Result<AttachmentContents> {
    read_stored(db, media_dir, id, false, scope).await
}

pub async fn read_deleted_attachment_file(
    db: &Db,
    media_dir: &Path,
    id: &AttachmentId,
    scope: &ReadScope,
) -> Result<AttachmentContents> {
    read_stored(db, media_dir, id, true, scope).await
}

async fn read_stored(
    db: &Db,
    media_dir: &Path,
    id: &AttachmentId,
    deleted: bool,
    scope: &ReadScope,
) -> Result<AttachmentContents> {
    let mut qb = sqlx::QueryBuilder::<sqlx::Sqlite>::new(
        "SELECT a.file_name, a.stored_name, a.deleted_at
         FROM task_attachments a JOIN tasks t ON t.id = a.task_id
         WHERE a.id = ",
    );
    qb.push_bind(id.as_str());
    scope.push_project_filter(&mut qb, crate::access::ProjectColumn::TaskAlias);
    let row: Option<(String, String, Option<String>)> =
        qb.build_query_as().fetch_optional(db.pool()).await?;

    let not_found = || {
        if deleted {
            crate::AppError::missing(&crate::DeletedAttachmentId::new(id.clone()))
        } else {
            crate::AppError::missing(id)
        }
    };

    let (file_name, stored_name, deleted_at) = row.ok_or_else(not_found)?;
    if deleted_at.is_some() != deleted {
        return Err(not_found());
    }

    let media = MediaStore::new(media_dir);
    let Some(data) = media.read(id.as_str(), &stored_name).await? else {
        return Err(AppError::not_found(format!(
            "the file {file_name} of the attachment {id} is gone from the media folder"
        )));
    };

    Ok(AttachmentContents { file_name, data })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_the_supported_extensions() {
        let markdown = attachment_format("README.MD").unwrap();
        assert_eq!(markdown.mime, "text/markdown");
        assert_eq!(markdown.kind, AttachmentKind::Text);

        let pdf = attachment_format("paper.pdf").unwrap();
        assert_eq!(pdf.kind, AttachmentKind::Pdf);

        let zip = attachment_format("dump.zip").unwrap();
        assert_eq!(zip.kind, AttachmentKind::File);

        assert!(attachment_format("binary.exe").is_none());
        assert!(attachment_format("no extension").is_none());
    }

    #[test]
    fn keeps_the_extension_inside_the_supported_shape() {
        assert_eq!(extension_of("notes.MD"), Some("md".to_owned()));
        assert_eq!(extension_of("archive.tar.gz"), Some("gz".to_owned()));
        assert_eq!(extension_of("file.this-is-long"), None);
        assert_eq!(extension_of(".env"), Some("env".to_owned()));
    }

    #[test]
    fn splits_the_media_folder_by_the_id_prefix() {
        let media = MediaStore::new("/media");
        let path = media.stored_path("ab12cd34", "ab12cd34.png");
        assert_eq!(path, Path::new("/media/ab/ab12cd34.png"));
    }
}
