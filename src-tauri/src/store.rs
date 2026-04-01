use std::collections::HashMap;
use std::sync::Mutex;

use crate::models::{Job, JobSummary};
use crate::utils::{format_time_hms, now_epoch_seconds};
use serde_json::Value;
use uuid::Uuid;

pub const LOG_LIMIT: usize = 800;
pub const MAX_STORED_JOBS: usize = 120;
pub const MAX_LISTED_JOBS: usize = 30;

pub struct JobStore {
    jobs: Mutex<HashMap<String, Job>>,
}

impl JobStore {
    pub fn new() -> Self {
        Self {
            jobs: Mutex::new(HashMap::new()),
        }
    }

    pub fn create(&self, action: &str) -> String {
        let job_id = Uuid::new_v4().simple().to_string()[0..10].to_string();
        let mut jobs = self.jobs.lock().expect("job lock poisoned");

        jobs.insert(
            job_id.clone(),
            Job {
                id: job_id.clone(),
                action: action.to_string(),
                status: "queued".to_string(),
                created_at: now_epoch_seconds(),
                started_at: None,
                finished_at: None,
                logs: Vec::new(),
                result: None,
                error: None,
            },
        );

        if jobs.len() > MAX_STORED_JOBS {
            let mut finished: Vec<(String, f64)> = jobs
                .values()
                .filter(|j| j.status == "done" || j.status == "error")
                .map(|j| (j.id.clone(), j.created_at))
                .collect();
            finished.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));

            let mut overflow = jobs.len().saturating_sub(MAX_STORED_JOBS);
            for (id, _) in finished {
                if overflow == 0 {
                    break;
                }
                if jobs.remove(&id).is_some() {
                    overflow = overflow.saturating_sub(1);
                }
            }
        }

        job_id
    }

    pub fn append_log(&self, job_id: &str, message: &str) {
        let mut jobs = self.jobs.lock().expect("job lock poisoned");
        if let Some(job) = jobs.get_mut(job_id) {
            let stamp = format_time_hms();
            job.logs.push(format!("{stamp} | {message}"));
            if job.logs.len() > LOG_LIMIT {
                let drain = job.logs.len() - LOG_LIMIT;
                job.logs.drain(0..drain);
            }
        }
    }

    pub fn mark_running(&self, job_id: &str) {
        let mut jobs = self.jobs.lock().expect("job lock poisoned");
        if let Some(job) = jobs.get_mut(job_id) {
            job.status = "running".to_string();
            job.started_at = Some(now_epoch_seconds());
        }
    }

    pub fn mark_done(&self, job_id: &str, result: Value) {
        let mut jobs = self.jobs.lock().expect("job lock poisoned");
        if let Some(job) = jobs.get_mut(job_id) {
            job.status = "done".to_string();
            job.result = Some(result);
            job.finished_at = Some(now_epoch_seconds());
        }
    }

    pub fn mark_error(&self, job_id: &str, error: String) {
        let mut jobs = self.jobs.lock().expect("job lock poisoned");
        if let Some(job) = jobs.get_mut(job_id) {
            job.status = "error".to_string();
            job.error = Some(error);
            job.finished_at = Some(now_epoch_seconds());
        }
    }

    pub fn get(&self, job_id: &str) -> Option<Job> {
        let jobs = self.jobs.lock().expect("job lock poisoned");
        jobs.get(job_id).cloned()
    }

    pub fn list_summary(&self) -> Vec<JobSummary> {
        let jobs = self.jobs.lock().expect("job lock poisoned");
        let mut out: Vec<JobSummary> = jobs
            .values()
            .map(|j| JobSummary {
                id: j.id.clone(),
                action: j.action.clone(),
                status: j.status.clone(),
                created_at: j.created_at,
                started_at: j.started_at,
                finished_at: j.finished_at,
                result: j.result.clone(),
                error: j.error.clone(),
            })
            .collect();

        out.sort_by(|a, b| {
            b.created_at
                .partial_cmp(&a.created_at)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        out.truncate(MAX_LISTED_JOBS);
        out
    }
}
