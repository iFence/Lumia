use std::io::Write;
use std::time::Instant;

use gpui_kit::Context;
use serde::Serialize;

use crate::app::LumiaApp;

#[derive(Debug, Serialize)]
struct StartupReport {
    schema_version: u8,
    measurement_scope: &'static str,
    first_image_layout_ms: f64,
}

pub(crate) struct StartupBenchmark {
    started_at: Instant,
    reported: bool,
}

impl StartupBenchmark {
    pub(crate) fn new(started_at: Instant) -> Self {
        Self {
            started_at,
            reported: false,
        }
    }

    fn report(&mut self) -> Option<StartupReport> {
        if self.reported {
            return None;
        }
        self.reported = true;
        Some(StartupReport {
            schema_version: 1,
            measurement_scope:
                "application launch through first decoded image layout; GPU present is excluded",
            first_image_layout_ms: self.started_at.elapsed().as_secs_f64() * 1_000.0,
        })
    }
}

impl LumiaApp {
    pub(crate) fn complete_startup_benchmark(&mut self, cx: &mut Context<Self>) {
        let Some(report) = self
            .startup_benchmark
            .as_mut()
            .and_then(StartupBenchmark::report)
        else {
            return;
        };
        if let Ok(json) = serde_json::to_string(&report) {
            println!("{json}");
            let _ = std::io::stdout().flush();
        }
        cx.quit();
    }
}
