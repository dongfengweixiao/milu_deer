use crate::dto::{
    BootstrapSnapshot, CreateTaskInput, UpdateTaskInput, compute_dashboard_summary,
};
use milu_deer_domain::entities::{
    LogQueryFilter, SyncTask, TaskStatus, UPDATE_CHECK_ENABLED, validate_task_params,
};
use milu_deer_domain::errors::DomainError;
use milu_deer_domain::ports::{FileStatusPublisher, LocalFileSystem, SyncRepository};
use std::time::{SystemTime, UNIX_EPOCH};

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Loads initial state (accounts, tasks, recent logs, settings, summary).
pub struct GetBootstrapUseCase<'a, R: SyncRepository> {
    repo: &'a R,
}

impl<'a, R: SyncRepository> GetBootstrapUseCase<'a, R> {
    pub fn new(repo: &'a R) -> Self {
        Self { repo }
    }

    pub fn execute(&self) -> Result<BootstrapSnapshot, DomainError> {
        let accounts = self.repo.list_accounts()?;
        let tasks = self.repo.list_tasks()?;
        let mut settings = self.repo.get_settings()?;
        settings.apply_update_check_policy(UPDATE_CHECK_ENABLED);
        let recent_logs = self.repo.query_logs(&LogQueryFilter {
            limit: 50,
            ..Default::default()
        })?;
        let summary = compute_dashboard_summary(&accounts, &tasks);

        Ok(BootstrapSnapshot {
            accounts,
            tasks,
            recent_logs,
            settings,
            summary,
            update_check_enabled: UPDATE_CHECK_ENABLED,
        })
    }
}

/// Creates a validated sync task adhering to all fn-sync-client rules.
pub struct CreateTaskUseCase<'a, R: SyncRepository, F: LocalFileSystem> {
    repo: &'a R,
    fs: &'a F,
    status_publisher: Option<&'a dyn FileStatusPublisher>,
}

impl<'a, R: SyncRepository, F: LocalFileSystem> CreateTaskUseCase<'a, R, F> {
    pub fn new(repo: &'a R, fs: &'a F) -> Self {
        Self {
            repo,
            fs,
            status_publisher: None,
        }
    }

    pub fn with_status_publisher(mut self, publisher: &'a dyn FileStatusPublisher) -> Self {
        self.status_publisher = Some(publisher);
        self
    }

    pub fn execute(&self, input: CreateTaskInput) -> Result<SyncTask, DomainError> {
        let account = self
            .repo
            .get_account(input.nas_acc_id)?
            .ok_or_else(|| DomainError::NotFound("NAS 账户不存在".into()))?;
        let existing = self.repo.list_tasks()?;

        validate_task_params(
            &input.name,
            &input.nas_path,
            &input.pc_path,
            &input.filter_rule,
            &existing,
            None,
        )?;
        self.fs.ensure_directory(&input.pc_path)?;

        let ts = now_ms();
        let task = SyncTask {
            id: 0,
            nas_acc_id: account.id,
            name: input.name.trim().to_owned(),
            address: account.address,
            conn_type: account.conn_type.as_str().to_owned(),
            mode: input.mode,
            nas_path: input.nas_path.trim().to_owned(),
            pc_path: input.pc_path.trim().to_owned(),
            status: TaskStatus::Idle,
            open_cloud: input.open_cloud,
            open_mirror: input.open_mirror,
            filter_rule: input.filter_rule,
            selective_paths: input.selective_paths,
            sync_snapshot: Vec::new(),
            total_items: 0,
            synced_items: 0,
            error_items: 0,
            upload_speed_bps: 0,
            download_speed_bps: 0,
            last_sync_at: None,
            last_error: None,
            created_at: ts,
            updated_at: ts,
        };

        let saved = self.repo.save_task(task)?;
        if let Some(publisher) = self.status_publisher {
            publisher.upsert_task(&saved);
        }
        Ok(saved)
    }
}

/// Updates an existing sync task (mode, filter rules, paths, selective sync, open_cloud).
pub struct UpdateTaskUseCase<'a, R: SyncRepository, F: LocalFileSystem> {
    repo: &'a R,
    fs: &'a F,
    status_publisher: Option<&'a dyn FileStatusPublisher>,
}

impl<'a, R: SyncRepository, F: LocalFileSystem> UpdateTaskUseCase<'a, R, F> {
    pub fn new(repo: &'a R, fs: &'a F) -> Self {
        Self {
            repo,
            fs,
            status_publisher: None,
        }
    }

    pub fn with_status_publisher(mut self, publisher: &'a dyn FileStatusPublisher) -> Self {
        self.status_publisher = Some(publisher);
        self
    }

    pub fn execute(&self, input: UpdateTaskInput) -> Result<SyncTask, DomainError> {
        let mut task = self
            .repo
            .get_task(input.task_id)?
            .ok_or_else(|| DomainError::NotFound(format!("未找到任务：{}", input.task_id)))?;
        let existing = self.repo.list_tasks()?;

        validate_task_params(
            &input.name,
            &input.nas_path,
            &input.pc_path,
            &input.filter_rule,
            &existing,
            Some(input.task_id),
        )?;
        self.fs.ensure_directory(&input.pc_path)?;

        let new_nas = input.nas_path.trim().to_owned();
        let new_pc = input.pc_path.trim().to_owned();
        let mode_changed = task.mode != input.mode;
        let mirror_widened = !task.open_mirror && input.open_mirror;
        let path_changed = task.nas_path != new_nas || task.pc_path != new_pc;

        task.name = input.name.trim().to_owned();
        task.mode = input.mode;
        task.nas_path = new_nas;
        task.pc_path = new_pc;
        task.open_cloud = input.open_cloud;
        task.open_mirror = input.open_mirror;
        task.filter_rule = input.filter_rule;
        task.selective_paths = input.selective_paths;
        if mode_changed || mirror_widened || path_changed {
            // Matches decompiled fn-sync-client rule (0x296c569): clearing baselines on mode change / widened deletion
            task.sync_snapshot.clear();
        }
        task.updated_at = now_ms();

        let saved = self.repo.save_task(task)?;
        if let Some(publisher) = self.status_publisher {
            publisher.upsert_task(&saved);
        }
        Ok(saved)
    }
}

/// Pauses, resumes, toggles on-demand sync, or deletes a task.
pub struct MutateTaskStateUseCase<'a, R: SyncRepository> {
    repo: &'a R,
    status_publisher: Option<&'a dyn FileStatusPublisher>,
}

impl<'a, R: SyncRepository> MutateTaskStateUseCase<'a, R> {
    pub fn new(repo: &'a R) -> Self {
        Self {
            repo,
            status_publisher: None,
        }
    }

    pub fn with_status_publisher(mut self, publisher: &'a dyn FileStatusPublisher) -> Self {
        self.status_publisher = Some(publisher);
        self
    }

    pub fn pause(&self, task_id: u64) -> Result<SyncTask, DomainError> {
        let mut task = self
            .repo
            .get_task(task_id)?
            .ok_or_else(|| DomainError::NotFound(format!("未找到任务：{task_id}")))?;
        task.status = TaskStatus::Paused;
        task.upload_speed_bps = 0;
        task.download_speed_bps = 0;
        task.updated_at = now_ms();
        let saved = self.repo.save_task(task)?;
        if let Some(publisher) = self.status_publisher {
            publisher.upsert_task(&saved);
        }
        Ok(saved)
    }

    pub fn resume(&self, task_id: u64) -> Result<SyncTask, DomainError> {
        let mut task = self
            .repo
            .get_task(task_id)?
            .ok_or_else(|| DomainError::NotFound(format!("未找到任务：{task_id}")))?;
        task.status = TaskStatus::Idle;
        task.last_error = None;
        task.updated_at = now_ms();
        let saved = self.repo.save_task(task)?;
        if let Some(publisher) = self.status_publisher {
            publisher.upsert_task(&saved);
        }
        Ok(saved)
    }

    pub fn set_open_cloud(&self, task_id: u64, open_cloud: bool) -> Result<SyncTask, DomainError> {
        let mut task = self
            .repo
            .get_task(task_id)?
            .ok_or_else(|| DomainError::NotFound(format!("未找到任务：{task_id}")))?;
        task.open_cloud = open_cloud;
        task.updated_at = now_ms();
        let saved = self.repo.save_task(task)?;
        if let Some(publisher) = self.status_publisher {
            publisher.upsert_task(&saved);
        }
        Ok(saved)
    }

    pub fn delete(&self, task_id: u64) -> Result<(), DomainError> {
        self.repo.delete_task(task_id)?;
        if let Some(publisher) = self.status_publisher {
            publisher.remove_task(task_id);
        }
        Ok(())
    }
}
