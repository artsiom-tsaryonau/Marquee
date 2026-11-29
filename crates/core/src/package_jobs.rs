//! Game package export, check and import for the desktop and browser UI.
//! Packages can be tens of gigabytes, so one job runs on its own thread and the
//! UI polls [`Core::package_job_status`].

use crate::{
    error::{AppError, Result},
    Core,
};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Default)]
pub struct PackageJob {
    running: bool,
    action: Option<String>,
    subject: Option<String>,
    error: Option<AppError>,
    result: Option<Value>,
}

/// One validated request. `source` is an edition ID to export, or a package path.
enum Request {
    Export {
        edition: String,
        out: PathBuf,
    },
    Import {
        package: PathBuf,
        into: Option<PathBuf>,
        dry_run: bool,
    },
}

fn absolute(value: &str) -> Result<PathBuf> {
    let path = PathBuf::from(value);
    if value.len() > 8192 || !path.is_absolute() {
        return Err(AppError::new("PORTABLE", "Choose an absolute path"));
    }
    Ok(path)
}

impl Core {
    pub(crate) fn package_job_running(&self) -> bool {
        self.package_job
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .running
    }

    pub fn package_job_status(&self) -> Value {
        let job = self.package_job.lock().unwrap_or_else(|e| e.into_inner());
        json!({"running":job.running,"action":job.action,"subject":job.subject,"error":job.error,"result":job.result})
    }

    /// Start `export` (an edition into the folder `target`), `inspect` or `import`
    /// (a package, optionally into the library folder `target`).
    pub fn package_job_start(
        self: &Arc<Self>,
        action: &str,
        source: &str,
        target: Option<&str>,
    ) -> Result<()> {
        let target = target.filter(|t| !t.is_empty()).map(absolute).transpose()?;
        let request = match action {
            "export" => Request::Export {
                edition: source.to_string(),
                out: target
                    .ok_or_else(|| AppError::new("PORTABLE", "Choose a folder for the package"))?,
            },
            "inspect" | "import" => Request::Import {
                package: absolute(source)?,
                into: target,
                dry_run: action == "inspect",
            },
            _ => return Err(AppError::new("PORTABLE", "Unknown package action")),
        };
        if action == "import" {
            self.storage_move_ready()?;
        }
        {
            let mut job = self.package_job.lock().unwrap_or_else(|e| e.into_inner());
            if job.running {
                return Err(AppError::new(
                    "PORTABLE",
                    "Another game package job is still running",
                ));
            }
            *job = PackageJob {
                running: true,
                action: Some(action.into()),
                subject: Some(source.into()),
                ..PackageJob::default()
            };
        }
        let core = Arc::clone(self);
        std::thread::spawn(move || {
            // A panic must not leave the job "running" for the rest of the session.
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                core.run_package_job(request)
            }))
            .unwrap_or_else(|_| {
                Err(AppError::new(
                    "PORTABLE",
                    "The package job stopped unexpectedly",
                ))
            });
            let mut job = core.package_job.lock().unwrap_or_else(|e| e.into_inner());
            job.running = false;
            match result {
                Ok(value) => job.result = Some(value),
                Err(error) => job.error = Some(error),
            }
        });
        Ok(())
    }

    fn run_package_job(&self, request: Request) -> Result<Value> {
        Ok(match request {
            Request::Export { edition, out } => {
                serde_json::to_value(self.export_package(&edition, &out)?)?
            }
            Request::Import {
                package,
                into,
                dry_run,
            } => serde_json::to_value(self.import_package(&package, into.as_deref(), dry_run)?)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn finished(core: &Core) -> Value {
        let start = Instant::now();
        loop {
            let status = core.package_job_status();
            if status["running"] == false {
                return status;
            }
            assert!(
                start.elapsed() < Duration::from_secs(20),
                "job did not finish"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn jobs_validate_requests_and_report_failures() {
        let data = tempfile::tempdir().unwrap();
        let core = Arc::new(Core::open_isolated(Some(data.path().to_path_buf()), false).unwrap());
        assert!(core.package_job_start("export", "edition", None).is_err());
        assert!(core
            .package_job_start("inspect", "relative.marquee", None)
            .is_err());
        assert!(core
            .package_job_start("delete", "/tmp/a.marquee", None)
            .is_err());
        assert_eq!(core.package_job_status()["action"], Value::Null);

        let missing = data.path().join("missing.marquee");
        core.package_job_start("inspect", missing.to_str().unwrap(), None)
            .unwrap();
        let status = finished(&core);
        assert_eq!(status["action"], "inspect");
        assert!(status["result"].is_null());
        assert!(status["error"]["message"].is_string(), "{status}");
    }
}
