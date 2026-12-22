use std::collections::VecDeque;
use std::fmt::{Debug, Write};
use std::io::{self, BufRead, BufReader, Read};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

use bevy::log::BoxedLayer;
use bevy::prelude::{App, Resource};
use nova_editor::i18n::{tr, Locale, TextKey};
use tracing::field::{Field, Visit};
use tracing::{Event, Level, Subscriber};
use tracing_subscriber::layer::{Context, Layer};

const LOG_LIMIT: usize = 512;
const LEVELS: [(Level, TextKey); 5] = [
    (Level::TRACE, TextKey::AllLevels),
    (Level::DEBUG, TextKey::DebugAndAbove),
    (Level::INFO, TextKey::InfoAndAbove),
    (Level::WARN, TextKey::WarningsAndErrors),
    (Level::ERROR, TextKey::ErrorsOnly),
];

#[derive(Clone, Resource)]
pub(crate) struct LogBuffer {
    records: Arc<Mutex<VecDeque<Arc<LogRecord>>>>,
    limit: usize,
}

impl LogBuffer {
    fn new(limit: usize) -> Self {
        Self {
            records: Arc::default(),
            limit,
        }
    }

    fn push(&self, record: LogRecord) {
        let mut records = self.records.lock().unwrap();
        if records.len() == self.limit {
            records.pop_front();
        }
        records.push_back(Arc::new(record));
    }

    fn clear(&self) {
        self.records.lock().unwrap().clear();
    }

    fn matching(&self, level: Level) -> Vec<Arc<LogRecord>> {
        self.records
            .lock()
            .unwrap()
            .iter()
            .filter(|record| record.level <= level)
            .cloned()
            .collect()
    }

    pub(crate) fn forward_runtime(
        &self,
        stream: impl Read + Send + 'static,
        stderr: bool,
        ctx: &egui::Context,
        locale: Locale,
    ) -> io::Result<JoinHandle<()>> {
        let (name, level) = if stderr {
            ("stderr", Level::WARN)
        } else {
            ("stdout", Level::INFO)
        };
        let buffer = self.clone();
        let ctx = ctx.clone();
        thread::Builder::new()
            .name(format!("nova-runtime-{name}"))
            .spawn(move || {
                let mut reader = BufReader::new(stream);
                let mut line = Vec::new();
                loop {
                    line.clear();
                    let (level, message, failed) = match reader.read_until(b'\n', &mut line) {
                        Ok(0) => break,
                        Ok(_) => {
                            if line.last() == Some(&b'\n') {
                                line.pop();
                                if line.last() == Some(&b'\r') {
                                    line.pop();
                                }
                            }
                            (level, String::from_utf8_lossy(&line).into_owned(), false)
                        }
                        Err(error) => (
                            Level::WARN,
                            message!(ReadRuntimeStreamFailed, name, error).render(locale),
                            true,
                        ),
                    };
                    buffer.push(LogRecord {
                        level,
                        target: "nova_runtime".into(),
                        message,
                    });
                    ctx.request_repaint();
                    if failed {
                        break;
                    }
                }
            })
    }
}

struct LogRecord {
    level: Level,
    target: String,
    message: String,
}

#[derive(Default)]
struct EventFields {
    message: String,
    fields: String,
    log_target: Option<String>,
}

impl Visit for EventFields {
    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == "log.target" {
            self.log_target = Some(value.to_owned());
        } else {
            self.record_debug(field, &value);
        }
    }

    fn record_debug(&mut self, field: &Field, value: &dyn Debug) {
        match field.name() {
            "message" => write!(self.message, "{value:?}").unwrap(),
            name if name.starts_with("log.") => {}
            name => write!(self.fields, " {name}={value:?}").unwrap(),
        }
    }
}

struct ConsoleLayer(LogBuffer);

impl<S: Subscriber> Layer<S> for ConsoleLayer {
    fn on_event(&self, event: &Event<'_>, _: Context<'_, S>) {
        let mut fields = EventFields::default();
        event.record(&mut fields);
        fields.message.push_str(&fields.fields);
        self.0.push(LogRecord {
            level: *event.metadata().level(),
            target: fields
                .log_target
                .unwrap_or_else(|| event.metadata().target().into()),
            message: fields.message,
        });
    }
}

pub(crate) fn log_layer(app: &mut App) -> Option<BoxedLayer> {
    let buffer = LogBuffer::new(LOG_LIMIT);
    app.insert_resource(buffer.clone());
    Some(Box::new(ConsoleLayer(buffer)))
}

pub(crate) struct Console {
    level: Level,
}

impl Default for Console {
    fn default() -> Self {
        Self {
            level: Level::TRACE,
        }
    }
}

impl Console {
    fn toolbar(&mut self, ui: &mut egui::Ui, locale: Locale) -> egui::Response {
        ui.horizontal_wrapped(|ui| {
            egui::ComboBox::from_id_salt("log_level")
                .selected_text(tr(
                    locale,
                    LEVELS
                        .iter()
                        .find(|(level, _)| *level == self.level)
                        .unwrap()
                        .1,
                ))
                .show_ui(ui, |ui| {
                    for (level, label) in LEVELS {
                        ui.selectable_value(&mut self.level, level, tr(locale, label));
                    }
                });
            ui.button(tr(locale, TextKey::Clear))
        })
        .inner
    }

    pub(crate) fn show(&mut self, ui: &mut egui::Ui, buffer: &LogBuffer, locale: Locale) {
        if self.toolbar(ui, locale).clicked() {
            buffer.clear();
        }
        ui.separator();

        let records = buffer.matching(self.level);
        if records.is_empty() {
            ui.weak(tr(locale, TextKey::NoLogs));
        }
        egui::ScrollArea::both()
            .stick_to_bottom(true)
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                for record in records {
                    ui.horizontal_top(|ui| {
                        ui.monospace(format!("{:<5}", record.level));
                        ui.weak(&record.target);
                        ui.monospace(&record.message);
                    });
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tracing_subscriber::prelude::*;

    #[test]
    fn captures_events_filters_levels_and_evicts_oldest() {
        let buffer = LogBuffer::new(2);
        let subscriber = tracing_subscriber::registry().with(ConsoleLayer(buffer.clone()));
        tracing::subscriber::with_default(subscriber, || {
            tracing::error!("old");
            tracing::info!(target: "nova_test", "current");
            tracing::warn!(code = 42, "warning");
        });

        let all = buffer.matching(Level::TRACE);
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].target, "nova_test");
        assert_eq!(all[0].message, "current");
        assert_eq!(all[1].message, "warning code=42");
        let warnings = buffer.matching(Level::WARN);
        assert_eq!(warnings.len(), 1);
        assert_eq!(warnings[0].level, Level::WARN);
        assert!(buffer.matching(Level::ERROR).is_empty());

        buffer.clear();
        assert!(buffer.matching(Level::TRACE).is_empty());
    }

    #[test]
    fn runtime_readers_forward_both_streams_with_their_levels() {
        let buffer = LogBuffer::new(8);
        let ctx = egui::Context::default();
        let stdout = buffer
            .forward_runtime(
                &b"script says hello\r\nlast line"[..],
                false,
                &ctx,
                Locale::En,
            )
            .unwrap();
        let stderr = buffer
            .forward_runtime(
                &b"warning\r\n\nnon-UTF8: \xff\n"[..],
                true,
                &ctx,
                Locale::En,
            )
            .unwrap();
        stdout.join().unwrap();
        stderr.join().unwrap();

        let records = buffer.matching(Level::INFO);
        assert!(records.iter().all(|record| record.target == "nova_runtime"));
        for (level, expected) in [
            (Level::INFO, &["script says hello", "last line"][..]),
            (Level::WARN, &["warning", "", "non-UTF8: �"][..]),
        ] {
            let actual: Vec<_> = records
                .iter()
                .filter(|record| record.level == level)
                .map(|record| record.message.as_str())
                .collect();
            assert_eq!(actual, expected);
        }
    }

    #[test]
    fn runtime_reader_handles_empty_stream_and_reports_read_failure() {
        struct BrokenPipe;

        impl Read for BrokenPipe {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err(io::ErrorKind::BrokenPipe.into())
            }
        }

        let buffer = LogBuffer::new(8);
        let ctx = egui::Context::default();
        buffer
            .forward_runtime(io::empty(), false, &ctx, Locale::En)
            .unwrap()
            .join()
            .unwrap();
        assert!(buffer.matching(Level::TRACE).is_empty());
        buffer
            .forward_runtime(BrokenPipe, false, &ctx, Locale::En)
            .unwrap()
            .join()
            .unwrap();
        let records = buffer.matching(Level::WARN);
        assert_eq!(records.len(), 1);
        assert!(records[0]
            .message
            .starts_with("Could not read nova_runtime stdout:"));
    }

    #[test]
    fn narrow_toolbar_wraps_clear_within_reach() {
        let ctx = egui::Context::default();
        let mut console = Console { level: Level::WARN };
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(120.0, 200.0),
            )),
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let toolbar_top = ui.cursor().top();
                let right = ui.clip_rect().right();
                let clear = console.toolbar(ui, Locale::En);

                assert!(clear.rect.top() >= toolbar_top + ui.spacing().interact_size.y);
                assert!(clear.rect.right() <= right);
                assert_eq!(clear.rect, clear.interact_rect);
            });
        });
    }
}
