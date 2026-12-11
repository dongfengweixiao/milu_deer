use milu_deer_domain::entities::{LogQueryFilter, SyncLogEntry};
use milu_deer_domain::errors::DomainError;
use milu_deer_domain::ports::{LocalFileSystem, SyncRepository};

pub struct ManageLogsUseCase<'a, R: SyncRepository, F: LocalFileSystem> {
    repo: &'a R,
    fs: &'a F,
}

impl<'a, R: SyncRepository, F: LocalFileSystem> ManageLogsUseCase<'a, R, F> {
    pub fn new(repo: &'a R, fs: &'a F) -> Self {
        Self { repo, fs }
    }

    pub fn query(&self, filter: &LogQueryFilter) -> Result<Vec<SyncLogEntry>, DomainError> {
        self.repo.query_logs(filter)
    }

    pub fn clear_all(&self) -> Result<(), DomainError> {
        self.repo.clear_logs()
    }

    pub fn export_all(&self) -> Result<String, DomainError> {
        let entries = self.repo.query_logs(&LogQueryFilter {
            limit: 5000,
            ..Default::default()
        })?;
        let mut out = String::from("time_ms,task_name,action,status,name,path,size,error\n");
        for e in entries {
            let status_str = if e.status.code() == 1 {
                "success"
            } else {
                "failed"
            };
            let err = e.failed_text.unwrap_or_default().replace(',', ";");
            out.push_str(&format!(
                "{},{},{},{},{},{},{},{}\n",
                e.created_at,
                e.task_name.replace(',', ";"),
                e.action_code.label_zh(),
                status_str,
                e.name.replace(',', ";"),
                e.path.replace(',', ";"),
                e.file_size,
                err
            ));
        }
        self.fs.export_logs_text(&out)
    }
}
