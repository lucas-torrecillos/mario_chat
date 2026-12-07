use opentelemetry::{global, trace::TracerProvider as _, KeyValue};
use opentelemetry_otlp::WithExportConfig;
use opentelemetry_sdk::{
    propagation::TraceContextPropagator,
    runtime,
    trace::{RandomIdGenerator, Sampler, TracerProvider},
    Resource,
};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt, EnvFilter};

pub struct TelemetryGuard {
    provider: TracerProvider,
}

impl Drop for TelemetryGuard {
    fn drop(&mut self) {
        // Force l'envoi des dernières traces avant l'arrêt du processus
        let _ = self.provider.shutdown();
    }
}

pub fn init_telemetry(service_name: &'static str, otlp_endpoint: &str) -> TelemetryGuard {
    // 1. Standard W3C pour propager les traces entre microservices (gRPC/HTTP)
    global::set_text_map_propagator(TraceContextPropagator::new());

    // 2. Exportateur OTLP vers Jaeger / Tempo / OpenTelemetry Collector
    let exporter = opentelemetry_otlp::SpanExporter::builder()
        .with_tonic()
        .with_endpoint(otlp_endpoint)
        .build()
        .expect("Échec de création de l'exportateur OTLP");

    let provider = TracerProvider::builder()
        .with_batch_exporter(exporter, runtime::Tokio)
        .with_sampler(Sampler::AlwaysOn)
        .with_id_generator(RandomIdGenerator::default())
        .with_resource(Resource::new(vec![KeyValue::new(
            "service.name",
            service_name,
        )]))
        .build();

    let tracer = provider.tracer(service_name);
    global::set_tracer_provider(provider.clone());

    // 3. Couche OpenTelemetry + Couche Logs (JSON en prod, lisible en dev via RUST_LOG)
    let telemetry_layer = tracing_opentelemetry::layer().with_tracer(tracer);
    let env_filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("info,realtime_service=debug"));

    let fmt_layer = tracing_subscriber::fmt::layer()
        .with_target(true)
        .with_thread_ids(true);

    tracing_subscriber::registry()
        .with(env_filter)
        .with(telemetry_layer)
        .with(fmt_layer)
        .init();

    TelemetryGuard { provider }
}
