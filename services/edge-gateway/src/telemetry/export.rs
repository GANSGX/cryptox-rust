//! Куда уходит журнал сервера: в терминал, а если заданы адреса, еще и в Loki и Tempo по OTLP.

use opentelemetry::trace::TracerProvider as _;
use opentelemetry_appender_tracing::layer::OpenTelemetryTracingBridge;
use opentelemetry_otlp::{LogExporter, Protocol, SpanExporter, WithExportConfig};
use opentelemetry_sdk::{Resource, logs::SdkLoggerProvider, trace::SdkTracerProvider};
use tracing_subscriber::{
    EnvFilter, Layer, filter::filter_fn, layer::SubscriberExt, util::SubscriberInitExt,
};

/// Держит отправку включенной и при остановке досылает то, что накопилось.
#[derive(Default)]
pub struct Exporter {
    traces: Option<SdkTracerProvider>,
    logs: Option<SdkLoggerProvider>,
}

impl Drop for Exporter {
    fn drop(&mut self) {
        // Наблюдение не должно мешать остановке: недосланное просто теряется
        if let Some(traces) = &self.traces {
            let _ = traces.shutdown();
        }
        if let Some(logs) = &self.logs {
            let _ = logs.shutdown();
        }
    }
}

fn service() -> Resource {
    Resource::builder().with_service_name("cryptox").build()
}

/// Включает журнал. `lookup` отдает значение переменной окружения.
pub fn start(lookup: impl Fn(&str) -> Option<String>) -> Result<Exporter, String> {
    let address = |name: &str| lookup(name).filter(|value| !value.trim().is_empty());
    let mut exporter = Exporter::default();
    if let Some(url) = address("CRYPTOX_TRACES_URL") {
        let spans = SpanExporter::builder()
            .with_http()
            .with_protocol(Protocol::HttpBinary)
            .with_endpoint(url)
            .build()
            .map_err(|e| format!("CRYPTOX_TRACES_URL: {e}"))?;
        let provider = SdkTracerProvider::builder()
            .with_resource(service())
            .with_batch_exporter(spans)
            .build();
        exporter.traces = Some(provider);
    }
    if let Some(url) = address("CRYPTOX_LOGS_URL") {
        let records = LogExporter::builder()
            .with_http()
            .with_protocol(Protocol::HttpBinary)
            .with_endpoint(url)
            .build()
            .map_err(|e| format!("CRYPTOX_LOGS_URL: {e}"))?;
        let provider = SdkLoggerProvider::builder()
            .with_resource(service())
            .with_batch_exporter(records)
            .build();
        exporter.logs = Some(provider);
    }
    // Свое, без записей самих библиотек отправки: иначе каждая отправка рождала бы следующую
    let is_own = || {
        filter_fn(|meta| {
            let target = meta.target();
            ["edge_gateway", "cryptox", "key_log_svc", "messaging_svc"]
                .iter()
                .any(|own| target.starts_with(own))
        })
    };
    let traces = exporter.traces.as_ref().map(|provider| {
        let tracer = provider.tracer("cryptox");
        tracing_opentelemetry::layer()
            .with_tracer(tracer)
            .with_filter(is_own())
    });
    let logs = exporter
        .logs
        .as_ref()
        .map(|provider| OpenTelemetryTracingBridge::new(provider).with_filter(is_own()));
    let level = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::registry()
        .with(level)
        .with(traces)
        .with(logs)
        .with(tracing_subscriber::fmt::layer())
        .try_init()
        .map_err(|e| e.to_string())?;
    Ok(exporter)
}
