pub mod ollama;
pub mod openai;
pub mod provider;

pub use provider::{ChatProvider, ProviderError};

/// Create the provider selected by the `PROVIDER` environment variable:
/// `ollama` (default) or `openai` (any OpenAI-compatible server).
pub fn from_env() -> Box<dyn ChatProvider> {
    let kind = std::env::var("PROVIDER")
        .unwrap_or_else(|_| "ollama".to_string())
        .to_lowercase();

    match kind.as_str() {
        "openai" => {
            if std::env::var("OPENAI_API_KEY")
                .ok()
                .filter(|k| !k.trim().is_empty())
                .is_none()
            {
                eprintln!("ВНИМАНИЕ: OPENAI_API_KEY не задан — сервер может отклонить запросы (401).");
            }
            Box::new(openai::OpenAiProvider::from_env())
        }
        "ollama" => Box::new(ollama::OllamaProvider::from_env()),
        other => {
            eprintln!("Неизвестный PROVIDER='{}', использую ollama.", other);
            Box::new(ollama::OllamaProvider::from_env())
        }
    }
}