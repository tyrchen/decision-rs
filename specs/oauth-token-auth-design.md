# OAuth Bearer Token 认证设计（Gemini keyless）

状态：已实现，随 0.8.0 发布；Gemini 线上已验证。日期：2026-11-30。基线：`77717ab` / v0.7.0。
本规格增量扩展 [统一后端设计](unified-decision-backends-design.md) 与 [Gemini Decisions 设计](gemini-decisions-design.md)，只替代下文明确列出的认证行为。

## 1. 目标与范围

让调用方以短期 OAuth access token 代替长期 API key 调用 Gemini Decisions（`POST https://generativelanguage.googleapis.com/v1beta/decisions`），从而通过 workload identity federation 等方式实现 keyless 部署。驱动场景：下游 monorepo 用 google-cloud-auth 的 `AccessTokenCredentials`（自带缓存与刷新）取得 token。

约束：decision-rs 保持 provider-neutral，不依赖任何 Google 认证 crate；token 的获取、缓存与刷新全部由调用方实现的抽象负责，SDK 只在每次 HTTP 尝试时向它要 token。

不在范围：内置任何 Google / AWS / Azure 凭证实现、环境变量自动构造 token 客户端（`from_env` 不变）、YAML 配置中的 token 设置。

## 2. 协议事实（2026-11-30 实测）

| 认证方式 | 请求头 | 结果 |
|---|---|---|
| API key | `x-goog-api-key: <key>` | 200（既有行为） |
| OAuth token | `Authorization: Bearer <token>` + `x-goog-user-project: <project>` | 200 |

`x-goog-user-project` 指定计费（quota）项目；Bearer 与 `x-goog-api-key` 不同时发送。过期或无效 token 返回 HTTP 401（`UNAUTHENTICATED`）。

## 3. 公开 API

| 接口 | 行为 |
|---|---|
| `trait TokenSource: Send + Sync + Debug`，`fn token(&self, fetch: TokenFetch) -> TokenFuture<'_>` | 调用方实现；返回 `SecretString` 或 `TokenError` |
| `type TokenFuture<'a> = Pin<Box<dyn Future<Output = Result<SecretString, TokenError>> + Send + 'a>>` | 手写 boxed future，保证 `Arc<dyn TokenSource>` 对象安全 |
| `type TokenError = Box<dyn std::error::Error + Send + Sync>` | 调用方任意错误类型 |
| `enum TokenFetch { Cached, Refresh }` | `Cached`：可返回缓存 token；`Refresh`：服务端刚以 401 拒绝，需绕过缓存 |
| `QuotaProject`（`FromStr` / `TryFrom<&str>` / `as_str` / `Display`） | 1..=128 字节，字母数字与 `-` `.` `:`（覆盖项目 ID、项目编号与旧式域名前缀 ID） |
| `Auth::Token { source, quota_project }`（`#[non_exhaustive]` 变体）与 `Auth::token(source, quota_project)` | 新增 `Auth` 变体；外部只能经构造函数创建，可模式匹配 |
| `ClientBuilder::token_source(Arc<dyn TokenSource>)`、`ClientBuilder::quota_project(QuotaProject)` | 与 `api_key` 互斥 |
| `Error::TokenSource(TokenError)` | token 源失败或返回非法 token；不重试 |
| `pub use secrecy::SecretString` | 实现方无需直接依赖 `secrecy` |

`Auth`、`Error` 均为 `#[non_exhaustive]`，新增变体、方法与类型不破坏既有调用，因此为 0.x 下的 minor（0.8.0），无需迁移文档。

### 异步 trait 形态

仓库规则要求需要 `dyn` 的异步 trait 使用 `async-trait`。此处改为在签名中直接写出 boxed future（即 `async-trait` 生成的形态）：公开 trait 若用 `#[async_trait]`，每个下游实现者也必须依赖并使用该宏；手写类型别名让实现者只需 `Box::pin(async move { … })`，SDK 也不新增依赖。原因记录在 `token.rs` 模块文档中。

## 4. 请求头

| 后端 | API key | Token |
|---|---|---|
| Gemini | `x-goog-api-key` | `Authorization: Bearer`；设置 quota project 时另加 `x-goog-user-project`；从不发送 `x-goog-api-key` |
| OpenAI、Jev、System One、Cloudflare、Clef System One | `Authorization: Bearer` | `Authorization: Bearer` |

非 Gemini 协议设置 quota project 时在构建期拒绝（`InvalidConfiguration("quota project requires the Gemini protocol")`），而不是静默忽略：该头对其他协议无意义，静默丢弃会掩盖配置错误。检查覆盖 builder 与 `Client::for_endpoint`（按 endpoint 协议判断）。

认证头值均 `set_sensitive(true)`；`Auth` 只持有 source，不保存 token，`Debug` 输出不含 token。

## 5. 请求生命周期

1. `Transport::request` 构建不含认证头的请求；`send` 在每次尝试中克隆请求并异步计算认证头（`Auth::headers`），token 在每次尝试时向 source 获取，SDK 不缓存。
2. token 获取位于 `timeout_at(deadline, …)` 之内，计入请求 deadline；在获取并发 permit 之前完成，不占用并发槽。
3. 返回的 token 校验：非空、≤ 8 KiB、全部为可见 ASCII；否则 `Error::TokenSource`，该次尝试不发送。
4. Token 模式下某次尝试得到 HTTP 401：以 `TokenFetch::Refresh` 重取 token 并立即重发该尝试一次；整个调用最多刷新一次，不循环。刷新尝试不消耗 `RetryConfig::max_attempts` 预算、不退避，且在关闭 `retry` feature 或 `RetryConfig::disabled()` 时仍生效（它是认证步骤而非重试）。`ResponseMeta::attempts` 计入该次 HTTP 请求。再次 401 返回 `Error::Authentication`。
5. API key 与匿名认证的 401 行为不变：直接 `Error::Authentication`。

## 6. 构建期校验

| 组合 | 结果 |
|---|---|
| `api_key` + `token_source` | `InvalidConfiguration("API key and token source are mutually exclusive")` |
| `api_key` + `quota_project` | `InvalidConfiguration("quota project requires a token source")` |
| 仅 `quota_project` 或无凭证 | `MissingCredentials` |
| `token_source` + `quota_project`，非 Gemini | `InvalidConfiguration("quota project requires the Gemini protocol")` |
| `token_source`（任意 provider），或 Gemini + `quota_project` | 成功 |

## 7. 验证

- 单元：`QuotaProject` 字符集与长度边界；token 边界校验；Gemini token 头为 sensitive，`Debug` 不泄露 token。
- wiremock（`tests/token.rs`）：Gemini token 模式发送 Bearer 与 `x-goog-user-project`（无 quota project 时不发送），不发送 `x-goog-api-key`；OpenAI token 模式只发 Bearer；401 后刷新一次成功（fetch 序列 `[Cached, Refresh]`，attempts = 2，关闭重试时仍生效）；持续 401 只发 2 次请求并返回 `Authentication`；API key 401 不刷新；token 源错误与非法 token 映射为 `TokenSource` 且零请求；构建期冲突矩阵。
- 线上（`#[ignore]`）：`make test-live-gemini-token` 读取 `GEMINI_ACCESS_TOKEN` 与 `GEMINI_QUOTA_PROJECT`。2026-11-30 以 workload identity federation 取得的 token（quota project `cellis`）实测通过：HTTP 200，单次尝试，286 input tokens，四个问题均有答案。
