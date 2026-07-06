//! HTTP 路由和请求处理器。
//!
//! 定义进程级 `/healthz`、控制台和 Markdown 预览接口。
//!
//! Gateway 与 Core 之间的业务调用已经改为进程内 `CoreService`，这里不再公开
//! 内部 respond 或 SSE 传入口，避免同进程组件保留长期双轨。

use axum::{
    Json, Router,
    body::Bytes,
    extract::State,
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
};
use pulldown_cmark::{Options, Parser, html};
use serde::Deserialize;
use serde_json::json;

use crate::{
    config::AppConfig,
    provider::{DynLlmProvider, status::UpstreamStatus},
    runtime::{
        knowledge::KnowledgeIndex,
        memory::MemoryStore,
        prompt::PromptConfig,
        query::DynQueryExecutor,
        rss::{RssFetcher, RssStore},
        session::SessionStore,
        todo::TodoStore,
        tools::DynRadarExecutor,
        train::DynTrainExecutor,
        weather::DynWeatherExecutor,
    },
    storage::notification::NotificationOutboxStore,
};

/// 应用全局状态，通过 Axum 的 State 注入到各处理器中。
#[derive(Clone)]
pub struct AppState {
    /// 全局应用配置。
    pub config: AppConfig,
    /// LLM 提供商（可为主备模式）。
    pub provider: DynLlmProvider,
    /// 最近一次真实上游调用的脱敏状态。
    pub upstream_status: UpstreamStatus,
    /// 联网搜索执行器。
    pub query_executor: DynQueryExecutor,
    /// 天气查询执行器。
    pub weather_executor: DynWeatherExecutor,
    /// 列车时刻查询执行器。
    pub train_executor: DynTrainExecutor,
    /// Codex / Claude Code Radar 公开数据读取执行器。
    pub radar_executor: DynRadarExecutor,
    /// 记忆存储。
    pub memory_store: MemoryStore,
    /// 会话存储。
    pub session_store: SessionStore,
    /// 待办事项存储。
    pub todo_store: TodoStore,
    /// 统一通知 Outbox 存储。
    pub notification_store: NotificationOutboxStore,
    /// RSS 订阅存储。
    pub rss_store: RssStore,
    /// RSS / Atom 拉取解析器。
    pub rss_fetcher: RssFetcher,
    /// 本地 Markdown 知识检索索引。
    pub knowledge_index: KnowledgeIndex,
    /// 提示词配置（system prompt 模板等）。
    pub prompt_config: PromptConfig,
}

/// 构建 Axum 路由树，注册所有 HTTP 端点。
pub fn build_router(state: AppState) -> Router {
    let console_enabled = state.config.web_console_enabled;
    let management_enabled = state.config.admin_management_token.is_some();
    let router = Router::new().route("/healthz", get(healthz));
    let router = if console_enabled {
        router.route("/console/", get(console_index)).route(
            "/api/v1/markdown/render",
            post(markdown_render).options(markdown_render_preflight),
        )
    } else {
        router
    };
    // 受控管理通路：仅在 ADMIN_MANAGEMENT_TOKEN 非空时注册。
    // 只读 GET 返回跨隔离列表；写操作 POST/PATCH/DELETE 一律 501 Not Implemented。
    let router = if management_enabled {
        router
            .route("/api/v1/management/health", get(management_health))
            .route(
                "/api/v1/management/todos",
                get(management_list_todos)
                    .post(management_not_implemented)
                    .patch(management_not_implemented)
                    .delete(management_not_implemented),
            )
            .route(
                "/api/v1/management/memories",
                get(management_list_memories)
                    .post(management_not_implemented)
                    .patch(management_not_implemented)
                    .delete(management_not_implemented),
            )
            .route(
                "/api/v1/management/rss",
                get(management_list_rss)
                    .post(management_not_implemented)
                    .patch(management_not_implemented)
                    .delete(management_not_implemented),
            )
            .route(
                "/api/v1/management/sessions",
                get(management_list_sessions)
                    .post(management_not_implemented)
                    .patch(management_not_implemented)
                    .delete(management_not_implemented),
            )
            .route(
                "/api/v1/management/providers",
                get(management_list_providers)
                    .post(management_not_implemented)
                    .patch(management_not_implemented)
                    .delete(management_not_implemented),
            )
            // 管理面板 SPA（自包含 HTML + CSS + JS 三件套，无外部 CDN 依赖）
            .route("/console/admin", get(management_console_admin))
            .route("/console/admin.css", get(management_console_admin_css))
            .route("/console/admin.js", get(management_console_admin_js))
    } else {
        router
    };
    router.with_state(state)
}

/// 健康检查端点，返回当前提供商和模型信息。
async fn healthz(State(state): State<AppState>) -> Json<serde_json::Value> {
    Json(json!({
        "ok": true,
        "provider": state.provider.name(),
        "model": state.provider.model(),
        "stream": state.provider.stream_enabled(),
        "upstream": state.upstream_status.snapshot(),
    }))
}

async fn console_index(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let mut response = with_console_cors(
        Html(include_str!("../../../runtime/static/index.html")).into_response(),
        &state,
        &headers,
    );
    response.headers_mut().insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(
            "default-src 'self'; style-src 'unsafe-inline'; script-src 'self' 'unsafe-inline'; img-src 'self' data:;",
        ),
    );
    response
}

#[derive(Debug, Deserialize)]
struct MarkdownRenderRequest {
    markdown: String,
}

async fn markdown_render(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if body.len() > 64 * 1024 {
        return with_console_cors(
            (
                StatusCode::PAYLOAD_TOO_LARGE,
                Json(json!({"ok": false, "error": "markdown payload too large"})),
            )
                .into_response(),
            &state,
            &headers,
        );
    }

    let payload = match serde_json::from_slice::<MarkdownRenderRequest>(&body) {
        Ok(payload) => payload,
        Err(_) => {
            return with_console_cors(
                (
                    StatusCode::BAD_REQUEST,
                    Json(json!({"ok": false, "error": "invalid markdown render payload"})),
                )
                    .into_response(),
                &state,
                &headers,
            );
        }
    };
    let html = render_markdown_html(&payload.markdown);
    with_console_cors(
        Json(json!({"ok": true, "html": html})).into_response(),
        &state,
        &headers,
    )
}

async fn markdown_render_preflight(State(state): State<AppState>, headers: HeaderMap) -> Response {
    // 跨站 `application/json` 请求会先发 OPTIONS 预检；这里必须显式返回允许的方法
    // 和请求头，否则 allowlist origin 仍会被浏览器拦下。
    with_console_preflight_cors(StatusCode::NO_CONTENT.into_response(), &state, &headers)
}

// === 受控管理通路 ===
//
// 以下 handler 仅在线 `ADMIN_MANAGEMENT_TOKEN` 非空时由 `build_router` 注册。
// 所有请求必须携带匹配的 `Authorization: Bearer <token>`，否则返回 401。
// 写操作（POST/PATCH/DELETE）统一返回 501 Not Implemented，不实现业务写、
// 不绕过 `CoreService` 现有确认流程。

/// 校验管理员 Token。返回 `Err(Response)` 表示鉴权失败应直接返回。
#[allow(clippy::result_large_err)]
fn require_admin_token(state: &AppState, headers: &HeaderMap) -> Result<(), Response> {
    let Some(expected) = state.config.admin_management_token.as_deref() else {
        return Err((
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({"ok": false, "error": "management disabled"})),
        )
            .into_response());
    };
    let provided = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|a| a.strip_prefix("Bearer "))
        .map(str::trim);
    match provided {
        Some(t) if t == expected => Ok(()),
        _ => Err((
            StatusCode::UNAUTHORIZED,
            Json(json!({"ok": false, "error": "unauthorized"})),
        )
            .into_response()),
    }
}

/// 写操作统一回 501，明示该通路当前不实现业务写、不绕过 CoreService 确认流程。
async fn management_not_implemented() -> Response {
    (
        StatusCode::NOT_IMPLEMENTED,
        Json(json!({
            "ok": false,
            "error": "not implemented",
            "hint": "写操作请走聊天指令（/todo、/memory、/rss）走原确认流程"
        })),
    )
        .into_response()
}

/// 管理面板 SPA 入口：服务自包含的 admin.html。
///
/// 页面本身只是静态 HTML（真正的安全边界在 API 的 Token 鉴权），
/// 但仅在管理通路启用时才注册路由，避免暴露一个永远无法登录的空壳页。
/// CSP 与 console_index 保持一致：default-src 'self'，无外部 CDN 依赖。
async fn management_console_admin(State(state): State<AppState>, headers: HeaderMap) -> Response {
    serve_admin_asset(
        include_str!("../../../runtime/static/admin.html"),
        "text/html; charset=utf-8",
        &state,
        &headers,
    )
}

/// 管理面板样式表。
async fn management_console_admin_css(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Response {
    serve_admin_asset(
        include_str!("../../../runtime/static/admin.css"),
        "text/css; charset=utf-8",
        &state,
        &headers,
    )
}

/// 管理面板脚本逻辑。
async fn management_console_admin_js(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Response {
    serve_admin_asset(
        include_str!("../../../runtime/static/admin.js"),
        "application/javascript; charset=utf-8",
        &state,
        &headers,
    )
}

/// 管理面板静态资源的统一响应 helper：注入 CORS 与 CSP 头。
/// CSP 允许 'self' 脚本/样式与 'unsafe-inline'（admin.html 内联的事件处理不受影响），
/// 但禁止任何外部 CDN，确保面板在离线/内网环境也能加载。
fn serve_admin_asset(
    content: &str,
    content_type: &str,
    state: &AppState,
    headers: &HeaderMap,
) -> Response {
    let mut response = with_console_cors(
        Response::builder()
            .header(header::CONTENT_TYPE, content_type)
            .body(axum::body::Body::from(content.to_owned()))
            .unwrap(),
        state,
        headers,
    );
    response.headers_mut().insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(
            "default-src 'self'; style-src 'self' 'unsafe-inline'; script-src 'self' 'unsafe-inline'; img-src 'self' data:;",
        ),
    );
    response
}

/// 管理通路心跳：返回当前 Provider/Model，便于面板确认鉴权与上游状态。
async fn management_health(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Err(denied) = require_admin_token(&state, &headers) {
        return denied;
    }
    Json(json!({
        "ok": true,
        "provider": state.provider.name(),
        "model": state.provider.model(),
        "stream": state.provider.stream_enabled(),
        "upstream": state.upstream_status.snapshot(),
    }))
    .into_response()
}

/// 脱敏：把超过 4 字节的 ID 保留前 4 字节 + `***`，否则统一返回 `***`。
/// 用于跨隔离只读路由的 user_id / group_id / guild_id / channel_id / target_id 字段。
fn mask_id_value(s: &str) -> String {
    let s = s.trim();
    if s.is_empty() {
        return String::new();
    }
    if s.len() <= 4 {
        return "***".to_owned();
    }
    let (head, _) = s.split_at(4);
    format!("{head}***")
}

/// 递归脱敏 JSON 值中的隔离 ID 字段，遵守管理通路「不返回完整 openid/群 ID」约束。
fn mask_ids_in_value(v: &mut serde_json::Value) {
    match v {
        serde_json::Value::Object(map) => {
            for (key, val) in map.iter_mut() {
                if matches!(
                    key.as_str(),
                    "user_id" | "group_id" | "guild_id" | "channel_id" | "target_id"
                ) {
                    if let serde_json::Value::String(s) = val {
                        *s = mask_id_value(s);
                    }
                } else {
                    mask_ids_in_value(val);
                }
            }
        }
        serde_json::Value::Array(arr) => {
            for v in arr {
                mask_ids_in_value(v);
            }
        }
        _ => {}
    }
}

/// 把一个可序列化对象转成脱敏后的 JSON Value。
fn masked_json_value<T: serde::Serialize>(item: &T) -> serde_json::Value {
    let mut value = serde_json::to_value(item).unwrap_or(serde_json::Value::Null);
    mask_ids_in_value(&mut value);
    value
}

/// 待办列表：跨 owner/scope 全量，user_id 脱敏。
async fn management_list_todos(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Err(denied) = require_admin_token(&state, &headers) {
        return denied;
    }
    match state.todo_store.list_all_admin() {
        Ok(items) => {
            let masked: Vec<_> = items.iter().map(masked_json_value).collect();
            Json(json!({"ok": true, "items": masked})).into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"ok": false, "error": format!("{}: {}", e.code(), e.message())})),
        )
            .into_response(),
    }
}

/// 记忆列表：跨 scope 全量，user_id/group_id 脱敏，`source_text` 不返回（更接近聊天原文）。
async fn management_list_memories(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Err(denied) = require_admin_token(&state, &headers) {
        return denied;
    }
    match state.memory_store.list_all_admin() {
        Ok(items) => {
            let masked: Vec<_> = items
                .iter()
                .map(|item| {
                    let mut v = masked_json_value(item);
                    if let serde_json::Value::Object(map) = &mut v {
                        map.remove("source_text");
                    }
                    v
                })
                .collect();
            Json(json!({"ok": true, "items": masked})).into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"ok": false, "error": format!("{}: {}", e.code(), e.message())})),
        )
            .into_response(),
    }
}

/// RSS 订阅列表：跨 scope 全量，`target_id`（推送目标原始 ID）脱敏。
async fn management_list_rss(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Err(denied) = require_admin_token(&state, &headers) {
        return denied;
    }
    match state.rss_store.list_all_admin() {
        Ok(items) => {
            let masked: Vec<_> = items.iter().map(masked_json_value).collect();
            Json(json!({"ok": true, "items": masked})).into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"ok": false, "error": e.to_string()})),
        )
            .into_response(),
    }
}

/// 会话列表：跨 scope 全量元数据，不含消息正文与 state_json；
/// user_id/group_id/guild_id/channel_id 脱敏。
async fn management_list_sessions(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Err(denied) = require_admin_token(&state, &headers) {
        return denied;
    }
    match state.session_store.list_all_admin() {
        Ok(items) => {
            let masked: Vec<_> = items.iter().map(masked_json_value).collect();
            Json(json!({"ok": true, "items": masked})).into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"ok": false, "error": e.to_string()})),
        )
            .into_response(),
    }
}

/// Provider 列表：当前进程实际只有一个 `DynLlmProvider`（可含内部 fallback），
/// 这里如实返回单个活动 Provider 的脱敏状态，不伪造多 Provider。
async fn management_list_providers(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Err(denied) = require_admin_token(&state, &headers) {
        return denied;
    }
    Json(json!({
        "ok": true,
        "items": [{
            "name": state.provider.name(),
            "model": state.provider.model(),
            "stream": state.provider.stream_enabled(),
            "upstream": state.upstream_status.snapshot(),
        }],
    }))
    .into_response()
}

fn render_markdown_html(markdown: &str) -> String {
    let mut options = Options::empty();
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_TASKLISTS);
    options.insert(Options::ENABLE_STRIKETHROUGH);
    let parser = Parser::new_ext(markdown, options);
    let mut html = String::new();
    html::push_html(&mut html, parser);
    let mut cleaner = ammonia::Builder::default();
    cleaner.add_tags(["input"]);
    cleaner.add_tag_attributes("input", ["type", "checked", "disabled"]);
    cleaner.clean(&html).to_string()
}

fn with_console_security(mut response: Response) -> Response {
    response.headers_mut().insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    response
        .headers_mut()
        .insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    response
}

fn with_console_cors(mut response: Response, state: &AppState, headers: &HeaderMap) -> Response {
    let Some(origin) = allowed_console_origin(state, headers) else {
        return with_console_security(response);
    };
    let Ok(value) = HeaderValue::from_str(origin) else {
        return with_console_security(response);
    };
    response
        .headers_mut()
        .insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, value);
    response
        .headers_mut()
        .insert(header::VARY, HeaderValue::from_static("origin"));
    with_console_security(response)
}

fn with_console_preflight_cors(
    mut response: Response,
    state: &AppState,
    headers: &HeaderMap,
) -> Response {
    let Some(origin) = allowed_console_origin(state, headers) else {
        return with_console_security(response);
    };
    let Ok(value) = HeaderValue::from_str(origin) else {
        return with_console_security(response);
    };
    response
        .headers_mut()
        .insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, value);
    response.headers_mut().insert(
        header::ACCESS_CONTROL_ALLOW_METHODS,
        HeaderValue::from_static("POST, OPTIONS"),
    );
    response.headers_mut().insert(
        header::ACCESS_CONTROL_ALLOW_HEADERS,
        HeaderValue::from_static("content-type"),
    );
    response.headers_mut().insert(
        header::VARY,
        HeaderValue::from_static(
            "origin, access-control-request-method, access-control-request-headers",
        ),
    );
    with_console_security(response)
}

fn allowed_console_origin<'a>(state: &'a AppState, headers: &'a HeaderMap) -> Option<&'a str> {
    let origin = headers.get(header::ORIGIN)?.to_str().ok()?;
    state
        .config
        .web_console_allowed_origins
        .iter()
        .map(String::as_str)
        .find(|allowed| *allowed == origin)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        config::{DEFAULT_DEEPSEEK_BASE_URL, DEFAULT_RSS_SUMMARY_MAX_CHARS, ProviderMode},
        error::LlmError,
        provider::{
            ChatOutcome, LlmProvider,
            status::{UpstreamStatus, observe_provider},
            types::{ChatRequest, TokenUsage},
        },
        runtime::{
            prompt::PromptConfig,
            query::{QueryExecutor, QueryOutcome, QueryRequest, QuerySource},
            rss::RssFetchConfig,
            session::SessionStore,
            tools::{RadarExecutor, RadarSnapshot, RadarTarget},
            train::{TrainExecutor, TrainSchedule, TrainScheduleRequest, TrainStop},
            weather::{
                CurrentWeather, DailyWeather, WeatherExecutor, WeatherLocation, WeatherOutcome,
                WeatherRequest, WeatherSupplement,
            },
        },
        storage::{APP_MIGRATIONS, database::SqliteDatabase, knowledge::KnowledgeStore},
        util::metrics::LlmMetrics,
    };
    use async_trait::async_trait;
    use axum::body::Body;
    use http_body_util::BodyExt;
    use std::{
        convert::Infallible,
        fs,
        sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        },
    };
    use tower::ServiceExt;

    #[derive(Clone)]
    struct MockProvider;

    #[derive(Clone)]
    struct CountingProvider {
        calls: Arc<AtomicUsize>,
    }

    struct MockQueryExecutor;

    struct MockWeatherExecutor;

    struct MockTrainExecutor;

    struct MockRadarExecutor;

    #[async_trait]
    impl LlmProvider for MockProvider {
        async fn chat(&self, _req: ChatRequest) -> Result<ChatOutcome, LlmError> {
            Ok(ChatOutcome {
                reply: "# 标题\n- hello".to_owned(),
                metrics: LlmMetrics {
                    provider: "mock".to_owned(),
                    model: "mock-model".to_owned(),
                    stream: true,
                    ttfe_ms: Some(1),
                    ttft_ms: Some(2),
                    total_latency_ms: 3,
                },
                usage: Some(TokenUsage {
                    input_tokens: None,
                    cached_input_tokens: None,
                    output_tokens: None,
                    total_tokens: None,
                }),
                fallback_used: false,
                executed_tools: Vec::new(),
                tool_results: Vec::new(),
            })
        }

        fn name(&self) -> &str {
            "mock"
        }

        fn model(&self) -> &str {
            "mock-model"
        }

        fn stream_enabled(&self) -> bool {
            true
        }
    }

    #[async_trait]
    impl LlmProvider for CountingProvider {
        async fn chat(&self, req: ChatRequest) -> Result<ChatOutcome, LlmError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            MockProvider.chat(req).await
        }

        fn name(&self) -> &str {
            "counting-mock"
        }

        fn model(&self) -> &str {
            "mock-model"
        }

        fn stream_enabled(&self) -> bool {
            false
        }
    }

    #[async_trait]
    impl QueryExecutor for MockQueryExecutor {
        async fn query(&self, req: QueryRequest) -> Result<QueryOutcome, LlmError> {
            Ok(QueryOutcome {
                answer: format!("web answer: {}", req.query),
                sources: vec![QuerySource {
                    title: "Source A".to_owned(),
                    url: "https://a.test".to_owned(),
                    snippet: "snippet".to_owned(),
                }],
                provider: "mock-query".to_owned(),
                elapsed_ms: 7,
            })
        }

        fn provider_name(&self) -> &'static str {
            "mock-query"
        }
    }

    #[async_trait]
    impl WeatherExecutor for MockWeatherExecutor {
        async fn weather(&self, req: WeatherRequest) -> Result<WeatherOutcome, LlmError> {
            Ok(WeatherOutcome {
                location: WeatherLocation {
                    id: Some("101210101".to_owned()),
                    name: req.city,
                    country: Some("中国".to_owned()),
                    admin1: Some("浙江".to_owned()),
                    admin2: Some("杭州".to_owned()),
                    timezone: Some("Asia/Shanghai".to_owned()),
                    latitude: 30.29365,
                    longitude: 120.16142,
                },
                current: CurrentWeather {
                    time: "2026-06-12T20:15".to_owned(),
                    temperature_c: 27.7,
                    apparent_temperature_c: Some(28.5),
                    weather_code: 3,
                    humidity_percent: None,
                    precipitation_mm: None,
                    pressure_hpa: None,
                    wind_direction: None,
                    wind_scale: None,
                    wind_speed_kmh: Some(6.7),
                },
                daily: vec![DailyWeather {
                    date: "2026-06-12".to_owned(),
                    weather_code: 3,
                    weather_day: None,
                    weather_night: None,
                    temperature_max_c: 32.5,
                    temperature_min_c: 21.0,
                    precipitation_probability_max: Some(2),
                    precipitation_mm: None,
                    humidity_percent: None,
                    wind_direction_day: None,
                    wind_scale_day: None,
                }],
                provider: "mock-weather".to_owned(),
                elapsed_ms: 7,
                forecast_days: req.forecast_days,
                alerts: WeatherSupplement::default(),
                air_quality: WeatherSupplement::default(),
                life_indices: WeatherSupplement::default(),
            })
        }

        fn provider_name(&self) -> &'static str {
            "mock-weather"
        }
    }

    #[async_trait]
    impl TrainExecutor for MockTrainExecutor {
        async fn query_train_schedule(
            &self,
            req: TrainScheduleRequest,
        ) -> Result<TrainSchedule, LlmError> {
            Ok(TrainSchedule {
                train_code: req.train_code,
                travel_date: req.travel_date,
                start_station: "北京南".to_owned(),
                end_station: "上海虹桥".to_owned(),
                stops: vec![TrainStop {
                    station_no: 1,
                    station_name: "北京南".to_owned(),
                    arrive_time: None,
                    departure_time: Some("06:30".to_owned()),
                    stopover_minutes: None,
                    day_difference: 0,
                    day_difference_reliable: true,
                    station_train_code: "G1".to_owned(),
                }],
                full_train_code: None,
                corporation: None,
                train_style: None,
                dept_train: None,
            })
        }

        fn provider_name(&self) -> &'static str {
            "mock-train"
        }
    }

    #[async_trait]
    impl RadarExecutor for MockRadarExecutor {
        async fn radar(&self, _target: RadarTarget) -> Result<RadarSnapshot, LlmError> {
            Err(LlmError::provider("radar unused", "radar"))
        }

        fn provider_name(&self) -> &'static str {
            "mock-radar"
        }
    }

    fn write_prompt_set(dir: &std::path::Path) {
        fs::create_dir_all(dir).unwrap();
        for file_name in crate::runtime::prompt::PROMPT_FILES {
            fs::write(dir.join(file_name), format!("{file_name} content")).unwrap();
        }
    }

    fn test_state() -> AppState {
        let prompt_dir = std::env::temp_dir().join(format!(
            "qq-maid-route-prompt-test-{}",
            uuid::Uuid::new_v4()
        ));
        write_prompt_set(&prompt_dir);
        let app_db_file = std::env::temp_dir().join(format!(
            "qq-maid-route-app-test-{}.db",
            uuid::Uuid::new_v4()
        ));
        let database = SqliteDatabase::open(&app_db_file, APP_MIGRATIONS).unwrap();
        let knowledge_dir = std::env::temp_dir().join(format!(
            "qq-maid-route-knowledge-test-{}",
            uuid::Uuid::new_v4()
        ));
        let knowledge_index =
            KnowledgeIndex::new(KnowledgeStore::new(database.clone()), &knowledge_dir);
        knowledge_index.sync().unwrap();

        let upstream_status = UpstreamStatus::default();
        let provider = observe_provider(Arc::new(MockProvider), upstream_status.clone());
        AppState {
            config: AppConfig {
                provider: ProviderMode::OpenAi,
                model: "mock-model".to_owned(),
                model_route: crate::provider::types::ModelRoute::parse_config(
                    "mock-model",
                    "LLM_MODEL",
                )
                .unwrap(),
                agent_config: crate::config::AgentRuntimeConfig::from_legacy(
                    crate::config::LegacyAgentConfig {
                        main_model: "mock-model".to_owned(),
                        max_output_tokens: 1200,
                        openai_search_model: "mock-search-model".to_owned(),
                        tool_calling_enabled: false,
                        group_tool_calling_enabled: false,
                        tool_calling_max_rounds: 3,
                        group_llm_model: None,
                        private_llm_model: None,
                        group_openai_search_model: None,
                        private_openai_search_model: None,
                    },
                )
                .unwrap(),
                title_model: None,
                todo_model: None,
                memory_model: None,
                compact_model: None,
                translation_model: None,
                openai_search_model: "mock-search-model".to_owned(),
                openai_api_key: Some("test".to_owned()),
                openai_base_url: None,
                openai_api_mode: crate::config::OpenAiApiMode::Auto,
                deepseek_api_key: None,
                deepseek_base_url: DEFAULT_DEEPSEEK_BASE_URL.to_owned(),
                deepseek_model: "deepseek-chat".to_owned(),
                bigmodel_api_key: None,
                bigmodel_base_url: crate::config::DEFAULT_BIGMODEL_BASE_URL.to_owned(),
                bigmodel_model: "glm-5.2".to_owned(),
                stream: true,
                request_timeout_seconds: 5,
                ttft_warn_seconds: 30,
                media_max_bytes: crate::config::DEFAULT_MEDIA_MAX_BYTES,
                max_output_tokens: 1200,
                max_concurrent_responses: 4,
                tool_calling_enabled: false,
                tool_calling_group_enabled: false,
                tool_calling_max_rounds: 3,
                context_budget: qq_maid_llm::context_budget::ContextBudgetConfig {
                    context_window_chars: crate::config::DEFAULT_AGENT_CONTEXT_CHAR_LIMIT as usize,
                    output_reserve_chars: crate::config::DEFAULT_AGENT_CONTEXT_OUTPUT_RESERVE_CHARS
                        as usize,
                    protected_recent_turns:
                        crate::config::DEFAULT_AGENT_CONTEXT_PROTECTED_RECENT_TURNS as usize,
                },
                tool_result_max_chars: crate::config::DEFAULT_AGENT_TOOL_RESULT_CHAR_LIMIT as usize,
                status_display_name: crate::config::DEFAULT_STATUS_DISPLAY_NAME.to_owned(),
                server_host: "127.0.0.1".to_owned(),
                server_port: 8787,
                app_db_file: app_db_file.to_string_lossy().into_owned(),
                rss_enabled: true,
                rss_poll_interval_seconds: 300,
                rss_http_timeout_seconds: 15,
                rss_max_body_bytes: 2 * 1024 * 1024,
                rss_max_push_per_feed: 3,
                rss_summary_max_chars: DEFAULT_RSS_SUMMARY_MAX_CHARS,
                rss_seen_retention: 500,
                rss_push_max_failures: 3,
                rss_push_message_type: "markdown".to_owned(),
                todo_daily_reminder_enabled: false,
                todo_daily_reminder_time: crate::config::DailyReminderTime { hour: 9, minute: 0 },
                rss_allow_private_urls: true,
                prompt_dir: prompt_dir.to_string_lossy().into_owned(),
                prompt_dir_uses_builtin_defaults: false,
                knowledge_dir: knowledge_dir.to_string_lossy().into_owned(),
                qweather_api_key: "test-qweather-key".to_owned(),
                qweather_api_host: "https://api.qweather.com".to_owned(),
                qweather_geo_host: "https://geoapi.qweather.com".to_owned(),
                web_console_enabled: false,
                admin_management_token: None,
                web_console_allowed_origins: Vec::new(),
            },
            provider,
            upstream_status,
            query_executor: Arc::new(MockQueryExecutor),
            weather_executor: Arc::new(MockWeatherExecutor),
            train_executor: Arc::new(MockTrainExecutor),
            radar_executor: Arc::new(MockRadarExecutor),
            memory_store: MemoryStore::new(database.clone()),
            session_store: SessionStore::new(database.clone()),
            todo_store: TodoStore::new(database.clone()),
            notification_store: NotificationOutboxStore::new(database.clone()),
            rss_store: RssStore::new(database),
            rss_fetcher: RssFetcher::new(RssFetchConfig {
                allow_private_networks: true,
                ..RssFetchConfig::default()
            })
            .unwrap(),
            knowledge_index,
            prompt_config: PromptConfig::new(prompt_dir),
        }
    }

    async fn request_raw_response(
        state: AppState,
        method: &str,
        path: &str,
        value: Option<serde_json::Value>,
        accept: Option<&str>,
    ) -> (axum::http::StatusCode, axum::http::HeaderMap, Vec<u8>) {
        request_raw_response_with_origin(state, method, path, value, accept, None).await
    }

    /// 带可选 `Authorization` 头的请求 helper，用于受控管理通路鉴权测试。
    async fn request_raw_response_with_auth(
        state: AppState,
        method: &str,
        path: &str,
        value: Option<serde_json::Value>,
        auth: Option<&str>,
    ) -> (axum::http::StatusCode, serde_json::Value) {
        let app = build_router(state);
        let mut builder = axum::http::Request::builder()
            .method(method)
            .uri(path)
            .header("content-type", "application/json");
        if let Some(auth) = auth {
            builder = builder.header("authorization", auth);
        }
        let body = value
            .map(|value| Body::from(value.to_string()))
            .unwrap_or_else(Body::empty);
        let response = app.oneshot(builder.body(body).unwrap()).await.unwrap();
        let status = response.status();
        let body = response
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec();
        let json = serde_json::from_slice(&body).unwrap_or_else(|_| json!({}));
        (status, json)
    }

    async fn request_raw_response_with_origin(
        state: AppState,
        method: &str,
        path: &str,
        value: Option<serde_json::Value>,
        accept: Option<&str>,
        origin: Option<&str>,
    ) -> (axum::http::StatusCode, axum::http::HeaderMap, Vec<u8>) {
        let app = build_router(state);
        let mut builder = axum::http::Request::builder()
            .method(method)
            .uri(path)
            .header("content-type", "application/json");
        if let Some(accept) = accept {
            builder = builder.header("accept", accept);
        }
        if let Some(origin) = origin {
            builder = builder.header("origin", origin);
        }
        let body = value
            .map(|value| Body::from(value.to_string()))
            .unwrap_or_else(Body::empty);
        let response = app.oneshot(builder.body(body).unwrap()).await.unwrap();
        let status = response.status();
        let headers = response.headers().clone();
        let body = response
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec();
        (status, headers, body)
    }

    async fn request_response(
        state: AppState,
        method: &str,
        path: &str,
        value: Option<serde_json::Value>,
    ) -> (axum::http::StatusCode, serde_json::Value) {
        let (status, _headers, body) = request_raw_response(state, method, path, value, None).await;
        let json = serde_json::from_slice(&body).unwrap_or_else(|_| json!({}));
        (status, json)
    }

    async fn request_text_response(
        state: AppState,
        method: &str,
        path: &str,
        value: Option<serde_json::Value>,
        accept: Option<&str>,
    ) -> (axum::http::StatusCode, axum::http::HeaderMap, String) {
        let (status, headers, body) =
            request_raw_response(state, method, path, value, accept).await;
        let text = String::from_utf8_lossy(&body).into_owned();
        (status, headers, text)
    }

    fn standard_qq_payload(content: &str) -> serde_json::Value {
        json!({
            "scope_key": "group:g1",
            "content": content,
            "platform": "qq_official",
            "event_type": "FakeEvent",
            "user_id": "u1",
            "group_id": "g1",
            "message_id": "m1",
            "timestamp": "2026-06-10T10:00:00+08:00"
        })
    }

    #[tokio::test]
    async fn healthz_returns_ok() -> Result<(), Infallible> {
        let (status, json) = request_response(test_state(), "GET", "/healthz", None).await;

        assert_eq!(status, axum::http::StatusCode::OK);
        assert_eq!(json["ok"], true);
        assert_eq!(json["provider"], "mock");
        assert_eq!(json["model"], "mock-model");
        assert_eq!(json["upstream"]["state"], "unverified");
        Ok(())
    }

    #[tokio::test]
    async fn healthz_only_reads_status_without_calling_provider() -> Result<(), Infallible> {
        let mut state = test_state();
        let calls = Arc::new(AtomicUsize::new(0));
        let upstream_status = UpstreamStatus::default();
        state.provider = observe_provider(
            Arc::new(CountingProvider {
                calls: calls.clone(),
            }),
            upstream_status.clone(),
        );
        state.upstream_status = upstream_status;

        let (_status, json) = request_response(state, "GET", "/healthz", None).await;

        assert_eq!(calls.load(Ordering::SeqCst), 0);
        assert_eq!(json["upstream"]["state"], "unverified");
        Ok(())
    }

    #[tokio::test]
    async fn console_routes_are_not_registered_by_default() -> Result<(), Infallible> {
        let (console_status, _json) =
            request_response(test_state(), "GET", "/console/", None).await;
        let (render_status, _json) = request_response(
            test_state(),
            "POST",
            "/api/v1/markdown/render",
            Some(json!({"markdown":"# hi"})),
        )
        .await;

        assert_eq!(console_status, axum::http::StatusCode::NOT_FOUND);
        assert_eq!(render_status, axum::http::StatusCode::NOT_FOUND);
        Ok(())
    }

    #[tokio::test]
    async fn console_routes_work_when_enabled_without_wildcard_cors() -> Result<(), Infallible> {
        let mut state = test_state();
        state.config.web_console_enabled = true;
        let (status, headers, body) =
            request_text_response(state, "GET", "/console/", None, None).await;

        assert_eq!(status, axum::http::StatusCode::OK);
        assert!(body.contains("小女仆机器人"));
        assert!(
            headers
                .get(axum::http::header::ACCESS_CONTROL_ALLOW_ORIGIN)
                .is_none()
        );
        assert_eq!(
            headers
                .get(axum::http::header::X_CONTENT_TYPE_OPTIONS)
                .and_then(|value| value.to_str().ok()),
            Some("nosniff")
        );
        assert_eq!(
            headers
                .get(axum::http::header::X_FRAME_OPTIONS)
                .and_then(|value| value.to_str().ok()),
            Some("DENY")
        );
        let csp = headers
            .get(axum::http::header::CONTENT_SECURITY_POLICY)
            .and_then(|value| value.to_str().ok())
            .unwrap_or("");
        assert!(csp.contains("default-src 'self'"));
        assert!(csp.contains("style-src 'unsafe-inline'"));
        Ok(())
    }

    #[tokio::test]
    async fn markdown_render_endpoint_has_security_headers() -> Result<(), Infallible> {
        let mut state = test_state();
        state.config.web_console_enabled = true;
        let (_status, headers, _body) = request_raw_response_with_origin(
            state,
            "POST",
            "/api/v1/markdown/render",
            Some(json!({"markdown":"# hi"})),
            Some("application/json"),
            None,
        )
        .await;

        assert_eq!(
            headers
                .get(axum::http::header::X_CONTENT_TYPE_OPTIONS)
                .and_then(|value| value.to_str().ok()),
            Some("nosniff")
        );
        assert_eq!(
            headers
                .get(axum::http::header::X_FRAME_OPTIONS)
                .and_then(|value| value.to_str().ok()),
            Some("DENY")
        );
        Ok(())
    }

    #[tokio::test]
    async fn markdown_render_sanitizes_html_and_keeps_tables_and_tasks() -> Result<(), Infallible> {
        let mut state = test_state();
        state.config.web_console_enabled = true;
        let markdown = "# hi\n\n- [x] done\n\n| A | B |\n| - | - |\n| 1 | 2 |\n\n<script>alert(1)</script>\n[bad](javascript:alert(1))";
        let (_status, json) = request_response(
            state,
            "POST",
            "/api/v1/markdown/render",
            Some(json!({"markdown": markdown})),
        )
        .await;
        let html = json["html"].as_str().unwrap();

        assert_eq!(json["ok"], true);
        assert!(html.contains("<table>"));
        assert!(html.contains("checkbox"));
        assert!(!html.contains("<script"));
        assert!(!html.contains("javascript:"));
        Ok(())
    }

    #[tokio::test]
    async fn markdown_render_rejects_oversized_body() -> Result<(), Infallible> {
        let mut state = test_state();
        state.config.web_console_enabled = true;
        let markdown = "x".repeat(70 * 1024);
        let (status, _json) = request_response(
            state,
            "POST",
            "/api/v1/markdown/render",
            Some(json!({"markdown": markdown})),
        )
        .await;

        assert_eq!(status, axum::http::StatusCode::PAYLOAD_TOO_LARGE);
        Ok(())
    }

    #[tokio::test]
    async fn console_cors_allows_only_configured_origins() -> Result<(), Infallible> {
        let mut state = test_state();
        state.config.web_console_enabled = true;
        state.config.web_console_allowed_origins = vec!["https://console.example".to_owned()];
        let (_status, headers, _body) = request_raw_response_with_origin(
            state.clone(),
            "POST",
            "/api/v1/markdown/render",
            Some(json!({"markdown":"# hi"})),
            None,
            Some("https://console.example"),
        )
        .await;
        assert_eq!(
            headers
                .get(axum::http::header::ACCESS_CONTROL_ALLOW_ORIGIN)
                .and_then(|value| value.to_str().ok()),
            Some("https://console.example")
        );

        let (_status, headers, _body) = request_raw_response_with_origin(
            state,
            "POST",
            "/api/v1/markdown/render",
            Some(json!({"markdown":"# hi"})),
            None,
            Some("https://evil.example"),
        )
        .await;
        assert!(
            headers
                .get(axum::http::header::ACCESS_CONTROL_ALLOW_ORIGIN)
                .is_none()
        );
        Ok(())
    }

    #[tokio::test]
    async fn console_cors_preflight_allows_json_post_for_configured_origin()
    -> Result<(), Infallible> {
        let mut state = test_state();
        state.config.web_console_enabled = true;
        state.config.web_console_allowed_origins = vec!["https://console.example".to_owned()];
        let app = build_router(state);
        let response = app
            .oneshot(
                axum::http::Request::builder()
                    .method("OPTIONS")
                    .uri("/api/v1/markdown/render")
                    .header(axum::http::header::ORIGIN, "https://console.example")
                    .header(axum::http::header::ACCESS_CONTROL_REQUEST_METHOD, "POST")
                    .header(
                        axum::http::header::ACCESS_CONTROL_REQUEST_HEADERS,
                        "content-type",
                    )
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let headers = response.headers();

        assert_eq!(response.status(), axum::http::StatusCode::NO_CONTENT);
        assert_eq!(
            headers
                .get(axum::http::header::ACCESS_CONTROL_ALLOW_ORIGIN)
                .and_then(|value| value.to_str().ok()),
            Some("https://console.example")
        );
        assert_eq!(
            headers
                .get(axum::http::header::ACCESS_CONTROL_ALLOW_METHODS)
                .and_then(|value| value.to_str().ok()),
            Some("POST, OPTIONS")
        );
        assert_eq!(
            headers
                .get(axum::http::header::ACCESS_CONTROL_ALLOW_HEADERS)
                .and_then(|value| value.to_str().ok()),
            Some("content-type")
        );
        assert_eq!(
            headers
                .get(axum::http::header::VARY)
                .and_then(|value| value.to_str().ok()),
            Some("origin, access-control-request-method, access-control-request-headers")
        );
        Ok(())
    }

    #[tokio::test]
    async fn respond_route_is_not_registered() -> Result<(), Infallible> {
        let respond_path = format!("/{}/respond", "v1");
        let (status, _json) = request_response(
            test_state(),
            "POST",
            &respond_path,
            Some(standard_qq_payload("普通聊天")),
        )
        .await;

        assert_eq!(status, axum::http::StatusCode::NOT_FOUND);
        Ok(())
    }

    #[tokio::test]
    async fn legacy_http_routes_are_not_registered() -> Result<(), Infallible> {
        for (method, path, body) in [
            ("POST", "/query", Some(json!({"query": "Cloudflare D1"}))),
            ("GET", "/memory", None),
            ("POST", "/memory", Some(json!({"content": "记忆"}))),
            ("GET", "/memory/abcdef12", None),
            (
                "PATCH",
                "/memory/abcdef12",
                Some(json!({"content": "更新"})),
            ),
            ("DELETE", "/memory/abcdef12", None),
            (
                "POST",
                "/v1/chat",
                Some(json!({
                    "session_id": "group:g1",
                    "messages": [{"role": "user", "content": "hi"}]
                })),
            ),
        ] {
            let (status, _json) = request_response(test_state(), method, path, body).await;
            assert_eq!(status, axum::http::StatusCode::NOT_FOUND, "{method} {path}");
        }
        Ok(())
    }

    // === 受控管理通路测试 ===

    /// 默认未配置 `ADMIN_MANAGEMENT_TOKEN` 时，整组管理路由不注册，返回 404。
    #[tokio::test]
    async fn management_routes_not_registered_when_token_absent() -> Result<(), Infallible> {
        let state = test_state();
        assert!(state.config.admin_management_token.is_none());
        let (status, _json) =
            request_raw_response_with_auth(state, "GET", "/api/v1/management/health", None, None)
                .await;
        assert_eq!(status, axum::http::StatusCode::NOT_FOUND);
        Ok(())
    }

    /// 配置了 Token 但请求未携带 Authorization → 401。
    #[tokio::test]
    async fn management_rejects_missing_authorization() -> Result<(), Infallible> {
        let mut state = test_state();
        state.config.admin_management_token = Some("test-admin-token".to_owned());
        let (status, json) =
            request_raw_response_with_auth(state, "GET", "/api/v1/management/health", None, None)
                .await;
        assert_eq!(status, axum::http::StatusCode::UNAUTHORIZED);
        assert_eq!(json.get("ok").and_then(|v| v.as_bool()), Some(false));
        Ok(())
    }

    /// 配置了 Token 但 Bearer 值不匹配 → 401。
    #[tokio::test]
    async fn management_rejects_wrong_token() -> Result<(), Infallible> {
        let mut state = test_state();
        state.config.admin_management_token = Some("test-admin-token".to_owned());
        let (status, _json) = request_raw_response_with_auth(
            state,
            "GET",
            "/api/v1/management/health",
            None,
            Some("Bearer wrong-token"),
        )
        .await;
        assert_eq!(status, axum::http::StatusCode::UNAUTHORIZED);
        Ok(())
    }

    /// 正确 Bearer Token → 200 且返回 Provider 信息。
    #[tokio::test]
    async fn management_health_with_correct_token() -> Result<(), Infallible> {
        let mut state = test_state();
        state.config.admin_management_token = Some("test-admin-token".to_owned());
        let (status, json) = request_raw_response_with_auth(
            state,
            "GET",
            "/api/v1/management/health",
            None,
            Some("Bearer test-admin-token"),
        )
        .await;
        assert_eq!(status, axum::http::StatusCode::OK);
        assert_eq!(json.get("ok").and_then(|v| v.as_bool()), Some(true));
        assert!(json.get("provider").is_some());
        Ok(())
    }

    /// 写操作统一返回 501，即使鉴权通过也不实现业务写。
    #[tokio::test]
    async fn management_write_returns_not_implemented() -> Result<(), Infallible> {
        let mut state = test_state();
        state.config.admin_management_token = Some("test-admin-token".to_owned());
        for (method, path) in [
            ("POST", "/api/v1/management/todos"),
            ("PATCH", "/api/v1/management/todos"),
            ("DELETE", "/api/v1/management/todos"),
            ("POST", "/api/v1/management/memories"),
            ("POST", "/api/v1/management/rss"),
            ("POST", "/api/v1/management/sessions"),
            ("POST", "/api/v1/management/providers"),
        ] {
            let (status, json) = request_raw_response_with_auth(
                state.clone(),
                method,
                path,
                Some(json!({})),
                Some("Bearer test-admin-token"),
            )
            .await;
            assert_eq!(
                status,
                axum::http::StatusCode::NOT_IMPLEMENTED,
                "{method} {path}"
            );
            assert_eq!(json.get("ok").and_then(|v| v.as_bool()), Some(false));
        }
        Ok(())
    }

    /// 只读资源列表鉴权通过后返回 200 与 items 数组（空库也应为空数组）。
    #[tokio::test]
    async fn management_list_endpoints_return_items() -> Result<(), Infallible> {
        let mut state = test_state();
        state.config.admin_management_token = Some("test-admin-token".to_owned());
        for path in [
            "/api/v1/management/todos",
            "/api/v1/management/memories",
            "/api/v1/management/rss",
            "/api/v1/management/sessions",
            "/api/v1/management/providers",
        ] {
            let (status, json) = request_raw_response_with_auth(
                state.clone(),
                "GET",
                path,
                None,
                Some("Bearer test-admin-token"),
            )
            .await;
            assert_eq!(status, axum::http::StatusCode::OK, "GET {path}");
            assert_eq!(json.get("ok").and_then(|v| v.as_bool()), Some(true));
            assert!(json.get("items").map(|v| v.is_array()).unwrap_or(false));
        }
        Ok(())
    }

    /// 管理面板 SPA 三件套在 Token 启用时可访问，未启用时不注册。
    #[tokio::test]
    async fn management_console_admin_assets() -> Result<(), Infallible> {
        // 未启用时 → 404
        let state = test_state();
        assert!(state.config.admin_management_token.is_none());
        for path in ["/console/admin", "/console/admin.css", "/console/admin.js"] {
            let (status, _) =
                request_raw_response_with_auth(state.clone(), "GET", path, None, None).await;
            assert_eq!(
                status,
                axum::http::StatusCode::NOT_FOUND,
                "{path} 未启用应 404"
            );
        }
        // 启用时 → 200 + 正确 Content-Type
        let mut state = test_state();
        state.config.admin_management_token = Some("test-admin-token".to_owned());
        let app = build_router(state);
        for (path, expected_type) in [
            ("/console/admin", "text/html"),
            ("/console/admin.css", "text/css"),
            ("/console/admin.js", "application/javascript"),
        ] {
            let resp = app
                .clone()
                .oneshot(
                    axum::http::Request::builder()
                        .method("GET")
                        .uri(path)
                        .body(axum::body::Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(resp.status(), axum::http::StatusCode::OK, "GET {path}");
            let ct = resp
                .headers()
                .get(axum::http::header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .unwrap_or("");
            assert!(ct.starts_with(expected_type), "{path} Content-Type={ct}");
        }
        Ok(())
    }
}
