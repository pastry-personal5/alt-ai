//! Opt-in paired Ollama measurements. Run these against a disposable server.
//!
//! Plan for each comparison: ten pairs in two batches of five, alternating
//! which arm runs first. Each arm answers the same three tasks.
use super::*;
use crate::{
    OllamaLocalOptions, OllamaWarmupOptions, ProviderOptions,
    testing::{PeakMemory, Timed, timed},
};
use serde_json::json;
use std::{env, time::Instant};

const MODEL: &str = "qwen3.6:35b-a3b";
const CONTEXT: u32 = 8192;
const RESIDENT: i64 = 120;
const TASKS: [(&str, &str); 3] = [
    (
        "An invoice lists 3 pens at 4 dollars and 2 books at 11 dollars. \
         Reply with the total as digits only.",
        "34",
    ),
    (
        "An order shipped on 2031-03-28 and arrived 9 days later. \
         Reply with the arrival date as YYYY-MM-DD only.",
        "2031-04-06",
    ),
    (
        "Lena is older than Omar. Omar is older than Ruth. \
         Reply with the youngest person's name only.",
        "Ruth",
    ),
];

struct Server {
    endpoint: String,
    pid: u32,
    http: reqwest::Client,
}

impl Server {
    fn new() -> Self {
        let required = |name| env::var(name).expect(name);
        Self {
            endpoint: required("ALT_AI_MEASURE_OLLAMA"),
            pid: required("ALT_AI_MEASURE_OLLAMA_PID").parse().unwrap(),
            http: reqwest::Client::builder().no_proxy().build().unwrap(),
        }
    }

    fn profile(&self) -> Profile {
        Profile {
            id: "ollama-measure".into(),
            revision: 1,
            model: MODEL.into(),
            config: ConnectorConfig::OllamaLocal {
                endpoint: self.endpoint.clone(),
            },
            limits: Limits {
                no_progress: Duration::from_secs(240),
                ..Limits::default()
            },
        }
    }

    /// Bytes the server reports for loaded models. Zero means none is resident.
    async fn resident(&self) -> u64 {
        let reply = self.http.get(format!("{}/api/ps", self.endpoint));
        let body = reply.send().await.unwrap().text().await.unwrap();
        let body: Value = serde_json::from_str(&body).unwrap();
        let models = body["models"].as_array().unwrap();
        models
            .iter()
            .map(|model| model["size"].as_u64().unwrap())
            .sum()
    }

    async fn unload(&self) {
        let body = json!({"model":MODEL,"keep_alive":0}).to_string();
        let request = self.http.post(format!("{}/api/generate", self.endpoint));
        assert!(
            request
                .body(body)
                .send()
                .await
                .unwrap()
                .status()
                .is_success()
        );
        timeout(Duration::from_secs(60), async {
            while self.resident().await != 0 {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        })
        .await
        .unwrap();
    }
}

fn task(text: &str, tag: &str, think: bool, limit: u32) -> Request {
    Request {
        options: ProviderOptions::OllamaLocal(OllamaLocalOptions::new(
            CONTEXT, RESIDENT, think, limit, 0.0,
        )),
        // The tag starts the prompt, so one arm can't reuse the other's cache.
        ..Request::text(format!("Reference {tag}. {text}"))
    }
}

fn row(answer: &Timed, expected: &str) -> Value {
    let outcome = &answer.outcome;
    let ms = |time: Option<Duration>| time.map(|time| time.as_secs_f64() * 1000.0);
    let provider = outcome.provider_timings.unwrap_or_default();
    json!({"total_ms":ms(Some(answer.total)),"status":format!("{:?}", outcome.status),
        "correct":outcome.status == FinalStatus::Completed
            && outcome.text.trim().trim_end_matches('.') == expected,
        "load_ms":ms(provider.model_load),"prompt_ms":ms(provider.prompt_evaluation),
        "generation_ms":ms(provider.generation),
        "output_tokens":outcome.usage.output_tokens})
}

#[tokio::test]
#[ignore = "live local inference that unloads the model on a disposable server"]
async fn ollama_preload_paired_live() {
    let server = Server::new();
    let client = Client::new();
    for index in 0..10usize {
        for preload in [index % 2 == 0, index % 2 != 0] {
            server.unload().await;
            assert_eq!(server.resident().await, 0);
            let memory = PeakMemory::start(server.pid);
            let started = Instant::now();
            let mut warmup = None;
            if preload {
                let request = Request {
                    options: ProviderOptions::OllamaWarmup(OllamaWarmupOptions::new(
                        CONTEXT, RESIDENT,
                    )),
                    ..Request::default()
                };
                let loaded = timed(client.run(server.profile(), request)).await;
                assert_eq!(loaded.outcome.status, FinalStatus::Completed);
                assert_ne!(server.resident().await, 0);
                warmup = Some(loaded.total.as_secs_f64() * 1000.0);
            }
            let mut answers = Vec::new();
            for (text, expected) in TASKS {
                let tag = format!("{}{index}", if preload { "P" } else { "C" });
                let answer = timed(client.run(server.profile(), task(text, &tag, false, 64))).await;
                answers.push(row(&answer, expected));
            }
            let batch = started.elapsed().as_secs_f64() * 1000.0;
            println!(
                "SAMPLE {}",
                json!({"pair":index,"batch":index / 5,"candidate":preload,"warmup_ms":warmup,
                    "batch_ms":batch,"answers":answers,"peak_kib":memory.stop(),
                    "resident_bytes":server.resident().await})
            );
        }
    }
    server.unload().await;
}

#[tokio::test]
#[ignore = "live local inference on a disposable server"]
async fn ollama_thinking_paired_live() {
    let server = Server::new();
    let client = Client::new();
    server.unload().await;
    // Load once, so both arms start from the same residency.
    let loaded = client
        .run(server.profile(), task("Reply OK.", "W", false, 16))
        .await
        .unwrap()
        .result()
        .await;
    assert_eq!(loaded.status, FinalStatus::Completed);
    for index in 0..10usize {
        for off in [index % 2 == 0, index % 2 != 0] {
            assert_ne!(server.resident().await, 0);
            let memory = PeakMemory::start(server.pid);
            let started = Instant::now();
            let mut answers = Vec::new();
            for (text, expected) in TASKS {
                let tag = format!("{}{index}", if off { "N" } else { "T" });
                let answer =
                    timed(client.run(server.profile(), task(text, &tag, !off, 2048))).await;
                answers.push(row(&answer, expected));
            }
            let batch = started.elapsed().as_secs_f64() * 1000.0;
            println!(
                "SAMPLE {}",
                json!({"pair":index,"batch":index / 5,"candidate":off,"batch_ms":batch,
                    "answers":answers,"peak_kib":memory.stop(),
                    "resident_bytes":server.resident().await})
            );
        }
    }
    server.unload().await;
}
