use crate::chat_app::run_chat_app;

mod providers;
mod tools;
mod chat_app;

fn main() {
    // Load .env if present (optional; real environment variables win).
    let _ = dotenvy::dotenv();

    let _ = run_chat_app();
}