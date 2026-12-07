# 🔌 Проект Ollama

Локальное соединение с локальным сервером Ollama и Rust-приложение для работы с LLM моделями.

## 🧩 Провайдеры

Приложение работает через слой провайдеров (`src/providers/`) и поддерживает два бэкенда:

- **ollama** (по умолчанию) — локальный сервер Ollama;
- **openai** — любой OpenAI-совместимый API (api.openai.com, vLLM, LM Studio, llama.cpp server, ...).

Провайдер выбирается переменной окружения `PROVIDER` (`ollama` | `openai`). Настройки читаются
из окружения или файла `.env` (скопируйте `.env.example` в `.env`):

| Переменная | Провайдер | По умолчанию |
| --- | --- | --- |
| `PROVIDER` | оба | `ollama` |
| `OLLAMA_BASE_URL` | ollama | `http://localhost:11434` |
| `OPENAI_BASE_URL` | openai | `https://api.openai.com/v1` |
| `OPENAI_API_KEY` | openai | — (без ключа сервер может вернуть 401) |
| `OPENAI_MODEL` | openai | `gpt-4o-mini` (fallback при недоступности API) |

## 📋 Требования

1. **Ollama установлен** (https://ollama.ai)
2. **Rust** установлен
3. Оllama запущен: `ollama serve`

## ✅ Доступность Ollama API

Проверьте, запущен ли Ollama на локальной машине командой:

```bash
# Windows PowerShell в OpenCode
ollama list
ollama serve
```

## 🚀 Установка модели по умолчанию

Для запуска с базовой моделью (рекомендуется):

```powershell
ollama pull llama3
ollama run llama3
```

Или другие модели: `mistral`, `gemma2`, `phi3` и др.

## 🔌 Подключение к проекту

1. Убедитесь, что Ollama запущен (`ollama serve`)
2. Запустите проект:
   ```powershell
   cargo run
   ```

## 📖 Инструкции по получению доступных моделей

В терминале OpenCode выполните:

```powershell
ollama list
```

Чтобы получить доступные модели Llama 3:

```powershell
ollama pull llama3
```

Это создаст модель `llama3` (около 5 ГБ) или используйте другие:
- `mistral`
- `gemma2`
- `phi3`

## 🧪 Взаимодействие с API

Ollama предоставляет REST API для:
- Список моделей
- Чат с LLM
- Загрузка/удаление моделей
- И другие операции.

API по умолчанию работает на порт `11434` с базовым URL `/api/tags` (список) и `/api/generate` (запрос).

## 🔧 Дополнительные настройки

Создайте `.env` файл на основе `.env.example`:

```powershell
ollama serve
```

Установка модели `llama3` в терминале локального компьютера:

```powershell
ollama pull llama3
```

## 📞 Контакты

- Оllama на GitHub: https://github.com/ollama/ollama
- Документация: https://ollama.ai/docs

## 📄 Лицензия

Проект распространяется по лицензии [MIT](LICENSE).
